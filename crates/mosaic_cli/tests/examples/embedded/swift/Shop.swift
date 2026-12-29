// Shows `Review` of `docs/guide/into-swiftui.md` in a window, uses it, says what came of it, and ends.
import SwiftUI
import WebKit

@MainActor
final class Book: ObservableObject {
  @Published var title = "Emma"
  @Published var stars = 2
}

@main
struct Shop: App {
  @StateObject private var book = Book()

  var body: some Scene {
    WindowGroup {
      VStack {
        Text("\(book.stars) stars")
        Review(title: book.title, stars: book.stars) { stars in book.stars = stars }
      }
      .frame(minWidth: 300)
      .task { await look(at: book) }
    }
  }
}

#if os(macOS)
typealias SystemView = NSView
@MainActor func roots() -> [NSView] { NSApplication.shared.windows.compactMap(\.contentView) }
#else
typealias SystemView = UIView
@MainActor func roots() -> [UIView] {
  UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
}
#endif

@MainActor
func page(in views: [SystemView]) -> WKWebView? {
  for view in views {
    if let found = view as? WKWebView ?? page(in: view.subviews) { return found }
  }
  return nil
}

/// Waits until this is so.
@MainActor
func see(_ what: String, _ isSo: () async -> Bool) async {
  for _ in 0..<150 {
    if await isSo() { return print("fine: \(what)") }
    try? await Task.sleep(nanoseconds: 200_000_000)
  }
  print("wrong: \(what)")
  exit(1)
}

@MainActor
func look(at book: Book) async {
  setvbuf(stdout, nil, _IONBF, 0)
  func answer(_ script: String) async -> String {
    let answer = try? await page(in: roots())?.evaluateJavaScript(script)
    return answer.map { "\($0)" } ?? ""
  }
  let chosen = "[...document.querySelectorAll('[role=radio]')].findIndex(star => star.ariaChecked === 'true') + 1"
  await see("the title goes in") { await answer("document.body.innerText").contains("Emma") }
  await see("the stars go in") { await answer(chosen) == "2" }
  await see("the view is as high as the page") { page(in: roots())?.frame.height == 84 }
  _ = await answer("document.querySelectorAll('[role=radio]')[3].click()")
  await see("the event comes out") { book.stars == 4 }
  await see("and what follows from it goes in") { await answer(chosen) == "4" }
  book.title = "Dune"
  await see("a changed value goes in") { await answer("document.body.innerText").contains("Dune") }
  print("done")
  exit(0)
}
