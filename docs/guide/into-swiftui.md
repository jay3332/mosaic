# Into a program with SwiftUI

You have a program with SwiftUI for iPhone, iPad or Mac, and want one part of it in Mosaic. This page puts a component in, gives it values, hears its events, and ships it.

> **What exists today.** There are two ways. A page in a `WKWebView` works in programs for iOS and macOS, and most of this chapter is about it. For iPhone and iPad there is also `mosaic build --lib --target ios`: a library for Xcode, and a `UIView` that shows its components without a browser. It is new, and [a section of its own](#without-a-page) has all of it. There is no finished view for AppKit yet.

The example is `Review`: the title of a book, and stars to give. SwiftUI says which book it is and how many stars it has, and hears how many somebody gives.

## The component

Make a folder `mosaic` beside your project, with a `mosaic.toml`:

```toml mosaic.toml
name = "books"
version = "1.0.0"
```

The component is in `mosaic/src/review.mos`. It knows nothing of Swift:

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

![The title "Emma", and below it five stars, four of them filled](into-swiftui.png)

That file is `mosaic/src/host.js`. `webkit.messageHandlers.host` is what the Swift code below listens to, and it calls `receive`:

```js src/host.js
const send = (kind, value = null) => webkit.messageHandlers.host.postMessage({ kind, value });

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

Build it into a folder `review`:

```sh
mosaic build mosaic --target web --out review
```

## In Xcode

Drag the folder `review` into your project and choose that it stays a folder: "Create folder references", not "Create groups". Then the program has a folder `review` with `index.html` in it, and new files in there come along by themselves.

`MosaicPage.swift` shows any such page. You need it once:

```swift swift/MosaicPage.swift
import SwiftUI
import UniformTypeIdentifiers
import WebKit

#if os(macOS)
typealias PlatformView = NSViewRepresentable
#else
typealias PlatformView = UIViewRepresentable
#endif

/// A page that `mosaic build --target web` has made, from a folder of the program.
struct MosaicPage: PlatformView {
  let folder: String
  /// What the page gets: numbers, texts, `Bool`, and lists and dictionaries of these.
  let values: [String: Any]
  /// What it says: the name of an event, and its value.
  let hear: (String, Any?) -> Void

  func makeCoordinator() -> PageHost { PageHost(folder: folder) }

  #if os(macOS)
  func makeNSView(context: Context) -> WKWebView { context.coordinator.open() }
  func updateNSView(_ view: WKWebView, context: Context) { context.coordinator.show(self) }
  #else
  func makeUIView(context: Context) -> WKWebView { context.coordinator.open() }
  func updateUIView(_ view: WKWebView, context: Context) { context.coordinator.show(self) }
  #endif
}

@MainActor
final class PageHost: NSObject, WKScriptMessageHandler, WKURLSchemeHandler, WKNavigationDelegate {
  private let folder: String
  private weak var view: WKWebView?
  private var page: MosaicPage?
  private var isReady = false
  private var shown: NSDictionary?

  init(folder: String) { self.folder = folder }

  func open() -> WKWebView {
    let configuration = WKWebViewConfiguration()
    configuration.setURLSchemeHandler(self, forURLScheme: "mosaic")
    configuration.userContentController.add(self, name: "host")
    let view = WKWebView(frame: .zero, configuration: configuration)
    view.navigationDelegate = self
    #if !os(macOS)
    // The view is as high as the page, so there is nothing to scroll.
    view.scrollView.isScrollEnabled = false
    #endif
    view.load(URLRequest(url: URL(string: "mosaic://\(folder)/index.html")!))
    self.view = view
    return view
  }

  /// Gives the page its values, if they are others than before.
  func show(_ page: MosaicPage) {
    self.page = page
    let values = page.values as NSDictionary
    guard isReady, let view, values != shown else { return }
    shown = values
    view.callAsyncJavaScript("receive(values)", arguments: ["values": page.values], in: nil, in: .page)
  }

  func userContentController(_: WKUserContentController, didReceive message: WKScriptMessage) {
    guard let said = message.body as? [String: Any], let kind = said["kind"] as? String, let page else { return }
    if kind == "ready" {
      (isReady, shown) = (true, nil)
      show(page)
    } else {
      page.hear(kind, said["value"])
    }
  }

  /// Scripts have to come from an address with a type, which files on a disk don't have.
  func webView(_: WKWebView, start task: any WKURLSchemeTask) {
    let url = task.request.url!
    let file = Bundle.main.resourceURL!.appendingPathComponent(folder + url.path)
    guard let data = try? Data(contentsOf: file) else {
      return task.didFailWithError(URLError(.fileDoesNotExist))
    }
    let type = UTType(filenameExtension: file.pathExtension)?.preferredMIMEType ?? "application/octet-stream"
    let head = ["Content-Type": type, "Content-Length": "\(data.count)"]
    task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: nil, headerFields: head)!)
    task.didReceive(data)
    task.didFinish()
  }

  func webView(_: WKWebView, stop task: any WKURLSchemeTask) {}

  /// The system ends pages in the background when it needs their memory.
  func webViewWebContentProcessDidTerminate(_ view: WKWebView) {
    isReady = false
    view.reload()
  }
}
```

`Review.swift` is the component, with the names and types that the rest of your program uses:

```swift swift/Review.swift
import SwiftUI

struct Review: View {
  let title: String
  let stars: Int
  let onRate: (Int) -> Void
  @State private var height: CGFloat = 84

  var body: some View {
    MosaicPage(folder: "review", values: ["title": title, "stars": stars]) { kind, value in
      switch kind {
      case "rate": onRate(value as? Int ?? 0)
      case "resize": height = value as? CGFloat ?? height
      default: break
      }
    }
    .frame(height: height)
  }
}
```

And you use it as any other view:

```swift
Review(title: book.title, stars: book.stars) { stars in book.stars = stars }
```

- **Values go in** as one dictionary each time that one of them changes. Its names and types are those of `Given`. If something is missing or has another type, the page stops and says so in its console. `view.isInspectable = true` in `open` lets you see that with Safari.
- **Events come out** with their name and a value. For another event, add a function to `host.js` and to `extern js`, and a `case` to `Review.swift`.
- **The stars belong to SwiftUI.** `Review` shows what it is given, so a press shows nothing until `onRate` has changed `stars`. If you want it otherwise, give the component a `state`.
- **The height** follows from the content, because the page tells it. The width is that of the place where the view is.
- **Light and dark** follow the system. What to do if your program decides that itself is in [Into React](into-react.md#light-and-dark).

The code needs iOS 15 or macOS 12. Mosaic looks after the browsers of the last two years, so the page is only sure to look right from iOS 18.2 and macOS 15.2 on.

## Ship it

Build the page before each archive. As a "Run Script" phase in front of "Copy Bundle Resources":

```sh
cd "$SRCROOT" && mosaic build mosaic --target web --out review
```

Xcode doesn't read the settings of your terminal, so write the whole path to `mosaic` if it isn't found. Turn "User Script Sandboxing" off for the target, because the script writes into the project.

Nothing is loaded from elsewhere, so the program needs no permission for it.

## What a page can and can't do

- VoiceOver reads what is inside, and the keyboard for Chinese or Japanese works as everywhere, because WebKit does both.
- A `Dialog`, `Popover` or menu can't be larger than the view. Let the component send an event, and open a sheet in SwiftUI.
- Each view is a program of its own, with its own services and some memory for WebKit. For a list, make the whole list one component.
- SwiftUI can't put its own views into the one of Mosaic.

## Without a page

On a Mac with Xcode, this makes a library for iPhone, iPad and their simulator from the same component. `main.mos` and `host.js` aren't needed for it:

```sh
mosaic build mosaic --lib --target ios --out books
```

The folder has `books.xcframework`, with the name from `mosaic.toml`, `MosaicView.swift`, and `licenses.txt`, whose texts belong into your app. If the component shows pictures or brings fonts, there is a folder `assets` too.

Drag `books.xcframework` and `MosaicView.swift` into your project, and `assets` as a folder, as above for `review`. Swift finds the functions of the component with `import books`: `review_new`, `review_set_title`, `review_on_rate`, and those that you export. Xcode links what they need. Leave the framework at *Embed & Sign*: then the app has its file with the reasons that the App Store wants for some functions of the system.

In a project with a `books.xcframework` that an older `mosaic` has made, it isn't embedded. The app still builds and runs with a new one, only without this file. Choose *Embed & Sign* for it once, under *Frameworks, Libraries, and Embedded Content* of the app.

`MosaicView` is a `UIView` that shows any component. It takes touches, a mouse and the keys, shows the keyboard for a text field, tells VoiceOver what is inside, and follows light and dark. A small class gives it the names and types of yours:

```swift uikit/ReviewView.swift
import SwiftUI
import books

final class ReviewView: MosaicView {
  var title = "" { didSet { change { review_set_title(instance, title) } } }
  var stars = 0 { didSet { change { review_set_stars(instance, Int32(stars)) } } }
  var onRate: (Int) -> Void = { _ in }

  convenience init() {
    self.init(review_new, view: review_view, free: review_free)
    review_on_rate(
      instance,
      { context, stars in
        MosaicView.hear(context) { (view: ReviewView) in view.onRate(Int(stars)) }
      }, context)
  }
}

/// The same for SwiftUI.
struct Review: UIViewRepresentable {
  let title: String
  let stars: Int
  let onRate: (Int) -> Void

  func makeUIView(context: Context) -> ReviewView { ReviewView() }

  func updateUIView(_ view: ReviewView, context: Context) {
    view.title = title
    view.stars = stars
    view.onRate = onRate
  }
}
```

With **UIKit**, `ReviewView()` is a view like any other. Its height follows from the content. With **SwiftUI**, `Review` is used as above.

- **Values** that the type of a property doesn't allow stop the program, as a wrong index of a list does. `review_set_title` says `false` for them, if you want to ask first.
- **All of it is for the main thread**, as for every view.
- **What a component wants from the system** happens: `open` shows an address, `copy` and `share` do what they say, and `tap` is felt. `MosaicLoop.shared.onAsk` hears it first, and is the only way for messages to the user, as `"notify"`.
- **Put all components into one package.** Two such libraries in one app have functions with the same names, and the linker refuses that.
- Text has the size that the component gives it: Dynamic Type doesn't change it yet. The marks for selected text and the menu of the system for it aren't there either.

`MosaicView.swift` is written again by each build, so don't change it.

On a Mac, `mosaic build --lib` makes the same library for programs of the Mac. There you would have to write the view for AppKit yourself: [Into Qt](into-qt.md) shows what it has to do.

A whole program is made by `mosaic build --target ios`: see [Ship it](19-shipping.md).

---

[Contents](README.md) · [Into React](into-react.md) · [Into Android](into-android.md) · [Into Qt](into-qt.md) · [Other languages](18-other-languages.md)
