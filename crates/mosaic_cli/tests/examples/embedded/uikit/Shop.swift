// Shows `Review` of `docs/guide/into-swiftui.md` in a view of its library, uses it, says what came of it, and ends.
import SwiftUI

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
      .task { await look(at: book) }
    }
  }
}

@MainActor
func windows() -> [UIWindow] {
  UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
}

@MainActor
func review(in views: [UIView]) -> ReviewView? {
  for view in views {
    if let found = view as? ReviewView ?? review(in: view.subviews) { return found }
  }
  return nil
}

/// Waits until this is so.
@MainActor
func see(_ what: String, _ isSo: () -> Bool) async {
  for _ in 0..<150 {
    if isSo() { return print("fine: \(what)") }
    try? await Task.sleep(nanoseconds: 200_000_000)
  }
  print("wrong: \(what)")
  exit(1)
}

/// Writes down how it looks, for whoever started this.
@MainActor
func draw() {
  guard let window = windows().first else { return }
  let picture = UIGraphicsImageRenderer(bounds: window.bounds).pngData { _ in
    window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
  }
  try? picture.write(to: URL.documents.appendingPathComponent("shop.png"))
}

extension URL {
  static var documents: URL { FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0] }
}

@MainActor
func look(at book: Book) async {
  setvbuf(stdout, nil, _IONBF, 0)
  // What VoiceOver finds.
  func all() -> [UIAccessibilityElement] {
    review(in: windows())?.accessibilityElements?.compactMap { $0 as? UIAccessibilityElement } ?? []
  }
  func has(_ text: String) -> Bool { all().contains { $0.accessibilityLabel == text } }
  func stars() -> [UIAccessibilityElement] { all().filter { $0.accessibilityTraits.contains(.button) } }
  func chosen() -> Int? { stars().firstIndex { $0.accessibilityTraits.contains(.selected) }.map { $0 + 1 } }
  await see("the title goes in") { has("Emma") }
  await see("the stars go in") { stars().count == 5 && chosen() == 2 }
  await see("the view is as high as the content") { (50...150).contains(review(in: windows())?.frame.height ?? 0) }
  await see("there is a picture") { review(in: windows())?.layer.contents != nil }
  if stars().count == 5 { _ = stars()[3].accessibilityActivate() }
  await see("the event comes out") { book.stars == 4 }
  await see("and what follows from it goes in") { chosen() == 4 }
  book.title = "Dune"
  await see("a changed value goes in") { has("Dune") }
  draw()
  print("done")
  exit(0)
}
