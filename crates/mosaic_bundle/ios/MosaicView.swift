// A view for the components of a library that `mosaic build --lib --target ios` has made. It belongs into the program, beside a small class for each
// component: the guide "Into a program with SwiftUI" has one. Each build of the library writes this file again.
import UIKit
import library

/// Shows an instance of a component, and gives it touches, keys and texts.
class MosaicView: UIView, UIGestureRecognizerDelegate {
  /// What the functions of the component take as their first argument.
  let instance: OpaquePointer
  /// What the functions `…_on_…` take as `context`, and `hear` makes this view of again.
  private(set) lazy var context = Unmanaged.passUnretained(self).toOpaque()

  /// The same instance for the functions of every view.
  fileprivate let view: OpaquePointer
  private let free: (OpaquePointer?) -> Void
  private var natural = CGSize.zero
  private var fingers: [ObjectIdentifier: Int32] = [:]
  private var hadFocus = false
  private var wasVisible = true
  /// The text field with the focus as of the last picture.
  fileprivate var field: Field?
  private lazy var input = TextInput(of: self)
  /// Somebody has touched the view, so a keyboard that was put away comes back.
  private var wantsKeyboard = false
  private var elements: [UInt64: Element] = [:]
  private var order: [Element]?

  /// Takes the functions of a component: `super.init(review_new, view: review_view, free: review_free)`.
  init(
    _ new: () -> OpaquePointer?, view: (OpaquePointer?) -> OpaquePointer?, free: @escaping (OpaquePointer?) -> Void
  ) {
    // Before the first instance.
    let loop = MosaicLoop.shared
    guard let made = new(), let its = view(made) else { fatalError("there is no memory for a view of Mosaic") }
    (instance, self.view, self.free) = (made, its, free)
    super.init(frame: .zero)
    isOpaque = false
    isMultipleTouchEnabled = true
    layer.contentsGravity = .topLeft
    // As high as the content, and as wide as there is room.
    setContentHuggingPriority(.required, for: .vertical)
    setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    addSubview(input)
    addGestureRecognizer(UIHoverGestureRecognizer(target: self, action: #selector(mosaicHover)))
    let wheel = UIPanGestureRecognizer(target: self, action: #selector(mosaicScroll))
    wheel.allowedScrollTypesMask = .all
    wheel.allowedTouchTypes = []
    wheel.delegate = self
    addGestureRecognizer(wheel)
    for name in [UIApplication.didEnterBackgroundNotification, UIApplication.willEnterForegroundNotification] {
      NotificationCenter.default.addObserver(self, selector: #selector(mosaicComesOrGoes), name: name, object: nil)
    }
    loop.add(self)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("a view of Mosaic isn't made by a storyboard") }

  deinit { free(instance) }

  /// Changes a property: `change { review_set_title(instance, title) }`. The function says whether the property can have this value.
  func change(_ set: () -> Bool) {
    precondition(set(), "the property can't have this value")
    MosaicLoop.shared.soon()
  }

  /// For the function that hears an event: `hear(context) { (view: ReviewView) in view.onRate(5) }`.
  nonisolated static func hear<V: MosaicView>(_ context: UnsafeMutableRawPointer?, _ act: @MainActor (V) -> Void) {
    guard let context else { return }
    MainActor.assumeIsolated {
      guard let view = Unmanaged<MosaicView>.fromOpaque(context).takeUnretainedValue() as? V else { return }
      act(view)
    }
  }

  // Pictures.

  /// How many ms there are until the next picture, and 0 for at once.
  fileprivate var wait: Double {
    window == nil || !wasVisible || bounds.width <= 0 ? .infinity : mosaic_next_frame(view)
  }

  fileprivate func paint() {
    if mosaic_frame(view) { show() }
    var (width, height): (Float, Float) = (0, 0)
    mosaic_natural(view, &width, &height)
    let now = CGSize(width: CGFloat(width), height: CGFloat(height))
    if now != natural {
      natural = now
      invalidateIntrinsicContentSize()
    }
    followField()
    // Nobody has asked for it otherwise.
    if order != nil { readTree() }
  }

  private func show() {
    var (width, height): (UInt32, UInt32) = (0, 0)
    guard let pixels = mosaic_pixels(view, &width, &height) else { return }
    let (wide, high) = (Int(width), Int(height))
    // The library paints the next picture into the same place.
    let data = Data(bytes: pixels, count: wide * high * 4) as CFData
    guard let provider = CGDataProvider(data: data), let colors = CGColorSpace(name: CGColorSpace.sRGB) else { return }
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    layer.contents = CGImage(
      width: wide, height: high, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: wide * 4, space: colors,
      bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider, decode: nil,
      shouldInterpolate: false, intent: .defaultIntent)
    CATransaction.commit()
  }

  override var intrinsicContentSize: CGSize { natural }

  override func layoutSubviews() {
    super.layoutSubviews()
    guard bounds.width > 0 else { return }
    let scale = window?.screen.scale ?? max(traitCollection.displayScale, 1)
    layer.contentsScale = scale
    // The height follows from a picture that is as wide.
    mosaic_resize(view, Float(bounds.width), Float(max(bounds.height, 1)), Float(scale))
    paint()
    MosaicLoop.shared.soon()
  }

  override func didMoveToWindow() {
    super.didMoveToWindow()
    mosaicComesOrGoes()
  }

  override func traitCollectionDidChange(_ before: UITraitCollection?) {
    super.traitCollectionDidChange(before)
    look()
  }

  @objc private func mosaicComesOrGoes() {
    let isVisible = window != nil && UIApplication.shared.applicationState != .background
    if isVisible != wasVisible {
      wasVisible = isVisible
      mosaic_visible(view, isVisible)
    }
    look()
  }

  /// Light or dark, movement, and the direction of writing.
  private func look() {
    guard window != nil else { return }
    mosaic_set_appearance(
      traitCollection.userInterfaceStyle == .dark, UIAccessibility.isReduceMotionEnabled,
      effectiveUserInterfaceLayoutDirection == .rightToLeft)
    MosaicLoop.shared.soon()
  }

  // Touches, and the mouse or trackpad of an iPad.

  private func send(_ touches: Set<UITouch>, _ event: UIEvent?, _ action: Int) {
    for touch in touches {
      let key = ObjectIdentifier(touch)
      let id = fingers[key] ?? (0...).first { !fingers.values.contains($0) } ?? 0
      let isOver = action == Int(MOSAIC_UP) || action == Int(MOSAIC_CANCEL)
      fingers[key] = isOver ? nil : id
      let kind: Int
      switch touch.type {
      case .pencil: kind = Int(MOSAIC_PEN)
      case .indirectPointer: kind = Int(MOSAIC_MOUSE)
      default: kind = Int(MOSAIC_TOUCH)
      }
      let isSecondary = event?.buttonMask.contains(.secondary) ?? false
      let button = isSecondary ? Int(MOSAIC_SECONDARY) : Int(MOSAIC_PRIMARY)
      let place = touch.location(in: self)
      _ = mosaic_pointer(
        view, Int32(action), Float(place.x), Float(place.y), Int32(kind), id, Int32(button), held(event?.modifierFlags ?? []))
    }
    MosaicLoop.shared.soon()
  }

  override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) { send(touches, event, Int(MOSAIC_DOWN)) }
  override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) { send(touches, event, Int(MOSAIC_MOVE)) }
  override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { send(touches, event, Int(MOSAIC_CANCEL)) }
  override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
    // Not earlier: it may become a scroll of what is around this view.
    if !input.isFirstResponder { becomeFirstResponder() }
    wantsKeyboard = true
    send(touches, event, Int(MOSAIC_UP))
  }

  @objc private func mosaicHover(_ recognizer: UIHoverGestureRecognizer) {
    let place = recognizer.location(in: self)
    let isOver = recognizer.state == .began || recognizer.state == .changed
    let action = isOver ? Int32(MOSAIC_MOVE) : Int32(MOSAIC_LEAVE)
    _ = mosaic_pointer(view, action, Float(place.x), Float(place.y), Int32(MOSAIC_MOUSE), 0, 0, held(recognizer.modifierFlags))
    MosaicLoop.shared.soon()
  }

  /// Asks with one px whether something in here scrolls that way. Otherwise what is around this view does.
  override func gestureRecognizerShouldBegin(_ recognizer: UIGestureRecognizer) -> Bool {
    guard let wheel = recognizer as? UIPanGestureRecognizer, wheel.delegate === self else {
      return super.gestureRecognizerShouldBegin(recognizer)
    }
    let speed = wheel.velocity(in: self)
    let isDown = abs(speed.y) >= abs(speed.x)
    let step: (CGFloat) -> CGFloat = { $0 > 0 ? -1 : 1 }
    return move(wheel, right: isDown ? 0 : step(speed.x), down: isDown ? step(speed.y) : 0)
  }

  @objc private func mosaicScroll(_ wheel: UIPanGestureRecognizer) {
    let moved = wheel.translation(in: self)
    wheel.setTranslation(.zero, in: self)
    // It says how the content moves.
    _ = move(wheel, right: -moved.x, down: -moved.y)
  }

  private func move(_ wheel: UIPanGestureRecognizer, right: CGFloat, down: CGFloat) -> Bool {
    let place = wheel.location(in: self)
    MosaicLoop.shared.soon()
    return mosaic_scroll(view, Float(place.x), Float(place.y), Float(right), Float(down), held(wheel.modifierFlags))
  }

  private func held(_ flags: UIKeyModifierFlags) -> Int32 {
    var held = 0
    if flags.contains(.shift) { held |= Int(MOSAIC_SHIFT) }
    if flags.contains(.control) { held |= Int(MOSAIC_CONTROL) }
    if flags.contains(.alternate) { held |= Int(MOSAIC_ALT) }
    if flags.contains(.command) { held |= Int(MOSAIC_META) }
    return Int32(held)
  }

  // The focus and keys.

  override var canBecomeFirstResponder: Bool { true }

  /// Tells the instance whether it has the focus, once everything has settled.
  fileprivate func followFocus() {
    let hasFocus = isFirstResponder || input.isFirstResponder
    if hasFocus != hadFocus {
      hadFocus = hasFocus
      mosaic_focus(view, hasFocus)
    }
  }

  @discardableResult
  override func becomeFirstResponder() -> Bool {
    MosaicLoop.shared.soon()
    return super.becomeFirstResponder()
  }

  @discardableResult
  override func resignFirstResponder() -> Bool {
    MosaicLoop.shared.soon()
    return super.resignFirstResponder()
  }

  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    let rest = presses.filter { press in
      guard let key = press.key else { return true }
      return !self.press(key, inField: false)
    }
    if !rest.isEmpty { super.pressesBegan(rest, with: event) }
  }

  /// Presses a key, and says whether something had a use for it. In a text field, what a key types comes from the system of the keyboard.
  fileprivate func press(_ key: UIKey, inField: Bool) -> Bool {
    let flags = key.modifierFlags
    let isShortcut = flags.contains(.command) || flags.contains(.control)
    let known: String?
    switch key.keyCode {
    case .keyboardReturnOrEnter, .keypadEnter: known = "enter"
    case .keyboardTab: known = "tab"
    case .keyboardEscape: known = "escape"
    case .keyboardDeleteOrBackspace: known = "backspace"
    case .keyboardDeleteForward: known = "delete"
    case .keyboardUpArrow: known = "up"
    case .keyboardDownArrow: known = "down"
    case .keyboardLeftArrow: known = "left"
    case .keyboardRightArrow: known = "right"
    case .keyboardHome: known = "home"
    case .keyboardEnd: known = "end"
    case .keyboardPageUp: known = "page_up"
    case .keyboardPageDown: known = "page_down"
    case .keyboardInsert: known = "insert"
    case .keyboardApplication, .keyboardMenu: known = "menu"
    case .keyboardF1: known = "f1"
    case .keyboardF2: known = "f2"
    case .keyboardF3: known = "f3"
    case .keyboardF4: known = "f4"
    case .keyboardF5: known = "f5"
    case .keyboardF6: known = "f6"
    case .keyboardF7: known = "f7"
    case .keyboardF8: known = "f8"
    case .keyboardF9: known = "f9"
    case .keyboardF10: known = "f10"
    case .keyboardF11: known = "f11"
    case .keyboardF12: known = "f12"
    case .keyboardSpacebar: known = inField && !isShortcut ? nil : "space"
    default: known = inField && !isShortcut ? nil : key.charactersIgnoringModifiers.lowercased()
    }
    // Keys such as F13 have a name in place of a character.
    guard let named = known, !named.isEmpty, !named.hasPrefix("uikeyinput") else {
      return false
    }
    var name = ""
    if flags.contains(.control) { name += "control+" }
    if flags.contains(.alternate) { name += "alt+" }
    if flags.contains(.shift) { name += "shift+" }
    if flags.contains(.command) { name += "meta+" }
    if press(name + named) { return true }
    return !inField && !isShortcut && !key.characters.isEmpty && mosaic_type(view, key.characters)
  }

  @discardableResult
  fileprivate func press(_ name: String) -> Bool {
    // The system tells people that a program reads it, so only then.
    if name.hasSuffix("+v") { mosaic_set_clipboard(UIPasteboard.general.string ?? "") }
    MosaicLoop.shared.soon()
    return mosaic_key(view, name)
  }

  // The text field.

  private func followField() {
    var told = mosaic_field()
    let new = mosaic_text_field(view, &told) ? Field(told) : nil
    let before = field
    // The caret can also move because something scrolls, which is nothing to the keyboard.
    let isOther = new?.text != before?.text || new?.from != before?.from || new?.to != before?.to
    if isOther, !input.isWriting { input.tells { field = new } } else { field = new }
    guard let now = new else {
      // The keys still come here, and the keyboard goes away.
      if input.isFirstResponder { becomeFirstResponder() }
      wantsKeyboard = false
      return
    }
    if before == nil || wantsKeyboard { input.becomeFirstResponder() }
    if let before, before.kind != now.kind || before.hasLines != now.hasLines { input.reloadInputViews() }
    wantsKeyboard = false
  }

  /// Changes the text of the field, and learns what has become of it.
  fileprivate func edit(_ change: (OpaquePointer) -> Void) {
    change(view)
    paint()
    MosaicLoop.shared.soon()
  }

  // VoiceOver.

  override var isAccessibilityElement: Bool {
    get { false }
    set {}
  }

  /// Nothing is done for this until somebody asks.
  override var accessibilityElements: [Any]? {
    get {
      if order == nil {
        order = []
        readTree(isFirst: true)
      }
      return order
    }
    set {}
  }

  private func readTree(isFirst: Bool = false) {
    var tree = mosaic_tree()
    guard mosaic_access(view, &tree) else { return }
    let items = Array(UnsafeBufferPointer(start: tree.items, count: tree.count))
    let children = Dictionary(grouping: items.dropFirst(), by: \.parent)
    var found: [Element] = []
    func visit(_ item: mosaic_item, inControl: Bool) {
      let isControl = item.actions & Int32(MOSAIC_PRESS | MOSAIC_INCREMENT | MOSAIC_DECREMENT | MOSAIC_SET_TEXT) != 0
      let inside = children[item.id] ?? []
      let says = item.label.pointee != 0 || item.value.pointee != 0
      // A control says what is written on it, so that isn't read once more.
      if isControl || (inside.isEmpty && says && !inControl) {
        let element = elements[item.id] ?? Element(accessibilityContainer: self)
        element.take(item, in: self)
        found.append(element)
      }
      for child in inside { visit(child, inControl: inControl || isControl) }
    }
    if let first = items.first { visit(first, inControl: false) }
    let isOther = found.map(\.id) != order?.map(\.id)
    order = found
    elements = Dictionary(found.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
    if isOther, !isFirst { UIAccessibility.post(notification: .layoutChanged, argument: nil) }
    if let said = tree.said { UIAccessibility.post(notification: .announcement, argument: String(cString: said)) }
  }

  fileprivate func assist(_ item: UInt64, _ action: Int, _ text: String? = nil) -> Bool {
    MosaicLoop.shared.soon()
    return mosaic_assist(view, item, Int32(action), text)
  }
}

/// Something in a view that VoiceOver reads and uses.
private final class Element: UIAccessibilityElement {
  private(set) var id: UInt64 = 0
  private var place = CGRect.zero
  private var actions = 0
  private weak var view: MosaicView?

  func take(_ item: mosaic_item, in view: MosaicView) {
    self.view = view
    id = item.id
    place = CGRect(x: CGFloat(item.x), y: CGFloat(item.y), width: CGFloat(item.width), height: CGFloat(item.height))
    actions = Int(item.actions)
    let text: (UnsafePointer<CChar>) -> String? = { $0.pointee == 0 ? nil : String(cString: $0) }
    accessibilityLabel = text(item.label) ?? text(item.placeholder)
    accessibilityValue = text(item.value)
    accessibilityHint = text(item.hint)
    accessibilityIdentifier = text(item.tag)
    var traits: UIAccessibilityTraits
    switch String(cString: item.role) {
    case "button", "menu_item", "tab", "checkbox", "switch", "radio", "combo_box": traits = .button
    case "link": traits = .link
    case "heading": traits = .header
    case "image": traits = .image
    case "search_field": traits = .searchField
    case "text": traits = .staticText
    default: traits = []
    }
    if actions & Int(MOSAIC_INCREMENT | MOSAIC_DECREMENT) != 0 { traits.insert(.adjustable) }
    if item.disabled { traits.insert(.notEnabled) }
    if item.selected || item.checked == 1 { traits.insert(.selected) }
    if item.live != 0 { traits.insert(.updatesFrequently) }
    accessibilityTraits = traits
  }

  override var accessibilityFrame: CGRect {
    get { view.map { UIAccessibility.convertToScreenCoordinates(place, in: $0) } ?? .zero }
    set {}
  }

  override func accessibilityActivate() -> Bool {
    guard let view else { return false }
    // A text field takes the focus instead.
    let action = actions & Int(MOSAIC_PRESS) != 0 ? Int(MOSAIC_PRESS) : Int(MOSAIC_FOCUS)
    return view.assist(id, action)
  }

  override func accessibilityIncrement() { _ = view?.assist(id, Int(MOSAIC_INCREMENT)) }
  override func accessibilityDecrement() { _ = view?.assist(id, Int(MOSAIC_DECREMENT)) }
  override func accessibilityElementDidBecomeFocused() {
    if actions & Int(MOSAIC_SHOW) != 0 { _ = view?.assist(id, Int(MOSAIC_SHOW)) }
  }
}

// The library calls these. The first one comes from any thread.

private nonisolated func wakes(_ context: UnsafeMutableRawPointer?) {
  DispatchQueue.main.async { MosaicLoop.shared.soon() }
}

private nonisolated func asks(_ context: UnsafeMutableRawPointer?, _ what: UnsafePointer<CChar>?, _ text: UnsafePointer<CChar>?) {
  guard let what = what.map({ String(cString: $0) }), let text = text.map({ String(cString: $0) }) else { return }
  // The component goes on first.
  DispatchQueue.main.async { MosaicLoop.shared.asked(what, text) }
}

/// The process ends after this, and then the report about it says why.
private nonisolated func stops(_ context: UnsafeMutableRawPointer?, _ code: UnsafePointer<CChar>?, _ message: UnsafePointer<CChar>?) {
  fatalError(message.map { String(cString: $0) } ?? "a component of Mosaic stopped")
}

/// All instances of the library are one program with one clock.
@MainActor
final class MosaicLoop: NSObject {
  static let shared = MosaicLoop()

  /// Hears what a component wants from the system: "open" with an address, "copy", "share", "tap" with what it says such as
  /// "success", "title", "close", or "notify" with a title and a text in two lines. It says whether that is done. If not, the first four happen as
  /// usual, and the others don't.
  var onAsk: (_ what: String, _ text: String) -> Bool = { _, _ in false }

  private let views = NSHashTable<MosaicView>.weakObjects()
  private var isSoon = false
  private var later: DispatchWorkItem?
  private lazy var pictures: CADisplayLink = {
    let link = CADisplayLink(target: self, selector: #selector(picture))
    link.isPaused = true
    link.add(to: .main, forMode: .common)
    return link
  }()

  private override init() {
    super.init()
    mosaic_set_language(Locale.preferredLanguages.first)
    mosaic_on_wake(wakes, nil)
    mosaic_on_ask(asks, nil)
    mosaic_on_stop(stops, nil)
  }

  fileprivate func add(_ view: MosaicView) {
    views.add(view)
    soon()
  }

  /// Lets the library go on as soon as what runs now is over. Everything that is set until then happens at once.
  func soon() {
    guard !isSoon else { return }
    isSoon = true
    DispatchQueue.main.async { MosaicLoop.shared.follow() }
  }

  private func follow() {
    isSoon = false
    views.allObjects.forEach { $0.followFocus() }
    var wait = mosaic_update()
    var wantsPicture = false
    for view in views.allObjects {
      let next = view.wait
      if next <= 0 { wantsPicture = true } else { wait = min(wait, next) }
    }
    pictures.isPaused = !wantsPicture
    later?.cancel()
    later = nil
    if !isSoon, wait < 1e9 {
      let work = DispatchWorkItem { MosaicLoop.shared.soon() }
      later = work
      DispatchQueue.main.asyncAfter(deadline: .now() + wait / 1000, execute: work)
    }
  }

  @objc private func picture() {
    for view in views.allObjects where view.wait <= 0 { view.paint() }
    soon()
  }

  fileprivate func asked(_ what: String, _ text: String) {
    if onAsk(what, text) { return }
    switch what {
    case "open":
      if let address = URL(string: text) { UIApplication.shared.open(address) }
    case "copy":
      UIPasteboard.general.string = text
    case "tap":
      switch text {
      case "selection": UISelectionFeedbackGenerator().selectionChanged()
      case "impact": UIImpactFeedbackGenerator(style: .medium).impactOccurred()
      case "success": UINotificationFeedbackGenerator().notificationOccurred(.success)
      case "warning": UINotificationFeedbackGenerator().notificationOccurred(.warning)
      default: UINotificationFeedbackGenerator().notificationOccurred(.error)
      }
    case "share":
      guard let view = views.allObjects.first(where: { $0.window != nil }) else { return }
      var top = view.window?.rootViewController
      while let next = top?.presentedViewController { top = next }
      let sheet = UIActivityViewController(activityItems: [text], applicationActivities: nil)
      // An iPad shows it beside something.
      sheet.popoverPresentationController?.sourceView = view
      sheet.popoverPresentationController?.sourceRect = CGRect(x: view.bounds.midX, y: view.bounds.midY, width: 1, height: 1)
      top?.present(sheet, animated: true)
    default:
      break
    }
  }
}

// Text -------------------------------------------------------------------------------------------------------------------------------------------

/// What the keyboard knows of a text field. Its places count the units of UTF-16, and those of the library code points.
private struct Field {
  let text: String
  let kind: String
  let from: Int
  let to: Int
  let hasLines: Bool
  let caret: CGRect

  init(_ told: mosaic_field) {
    let text = String(cString: told.text)
    let units = { (points: UInt32) in text.unicodeScalars.prefix(Int(points)).reduce(0) { $0 + UTF16.width($1) } }
    (self.text, kind, hasLines) = (text, String(cString: told.kind), told.multiline)
    (from, to) = (units(min(told.from, told.to)), units(max(told.from, told.to)))
    caret = CGRect(x: CGFloat(told.x), y: CGFloat(told.y), width: CGFloat(told.width), height: CGFloat(told.height))
  }

  /// Its text isn't told.
  var isSecret: Bool { kind == "password" || kind == "new_password" }
  var count: Int { text.utf16.count }

  func points(_ units: Int) -> UInt32 {
    let end = text.utf16.index(text.utf16.startIndex, offsetBy: max(0, min(units, count)))
    return UInt32(text.unicodeScalars[..<end].count)
  }

  func part(_ range: Range<Int>) -> String {
    (text as NSString).substring(with: NSRange(range.clamped(to: 0..<count)))
  }
}

private final class Place: UITextPosition {
  let at: Int
  init(_ at: Int) { self.at = at }
}

private final class Span: UITextRange {
  let range: Range<Int>
  init(_ from: Int, _ to: Int) { range = min(from, to)..<max(from, to) }
  override var start: UITextPosition { Place(range.lowerBound) }
  override var end: UITextPosition { Place(range.upperBound) }
  override var isEmpty: Bool { range.isEmpty }
}

/// What the keyboard writes into: a view without size that has the focus while a text field in the instance has it.
///
/// What an input method is still working on is in the text already, and is written over again until it is done.
private final class TextInput: UIView, UITextInput {
  private unowned let owner: MosaicView
  private var marked: Range<Int>?
  /// The text changes because of this.
  private(set) var isWriting = false
  weak var inputDelegate: (any UITextInputDelegate)?
  lazy var tokenizer: any UITextInputTokenizer = UITextInputStringTokenizer(textInput: self)
  var markedTextStyle: [NSAttributedString.Key: Any]?

  init(of owner: MosaicView) {
    self.owner = owner
    super.init(frame: .zero)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("it isn't made by a storyboard") }

  private var field: Field? { owner.field }
  override var canBecomeFirstResponder: Bool { true }

  @discardableResult
  override func becomeFirstResponder() -> Bool {
    MosaicLoop.shared.soon()
    return super.becomeFirstResponder()
  }

  @discardableResult
  override func resignFirstResponder() -> Bool {
    MosaicLoop.shared.soon()
    marked = nil
    return super.resignFirstResponder()
  }

  /// Tells the keyboard that the program has changed the text.
  func tells(_ change: () -> Void) {
    inputDelegate?.textWillChange(self)
    inputDelegate?.selectionWillChange(self)
    change()
    marked = nil
    inputDelegate?.selectionDidChange(self)
    inputDelegate?.textDidChange(self)
  }

  private func write(_ change: (OpaquePointer) -> Void) {
    isWriting = true
    owner.edit(change)
    isWriting = false
  }

  /// Writes over a part of the text.
  private func put(_ text: String, over range: Range<Int>) {
    guard let field else { return }
    write { _ = mosaic_replace($0, field.points(range.lowerBound), field.points(range.upperBound), text) }
  }

  private func press(_ name: String) { write { _ in owner.press(name) } }

  override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
    // Keys that type go to the system, which gets them by passing them on.
    let rest = presses.filter { press in
      guard let key = press.key, marked == nil else { return true }
      return !owner.press(key, inField: true)
    }
    if !rest.isEmpty { super.pressesBegan(rest, with: event) }
  }

  // What the keyboard writes.

  var hasText: Bool { field.map { $0.isSecret || $0.count > 0 } ?? false }

  func insertText(_ text: String) {
    guard let field else { return }
    if text == "\n" || text == "\t" {
      marked = nil
      return press(text == "\n" ? "enter" : "tab")
    }
    if let range = marked, !field.isSecret {
      marked = nil
      return put(text, over: range)
    }
    write { _ = mosaic_type($0, text) }
  }

  func deleteBackward() {
    marked = nil
    press("backspace")
  }

  func setMarkedText(_ text: String?, selectedRange: NSRange) {
    guard let field, !field.isSecret else { return }
    let text = text ?? ""
    let range = marked ?? field.from..<field.to
    put(text, over: range)
    let end = range.lowerBound + text.utf16.count
    marked = text.isEmpty ? nil : range.lowerBound..<end
    guard selectedRange.location != NSNotFound else { return }
    let caret = min(range.lowerBound + selectedRange.location + selectedRange.length, end)
    if caret != end { choose(caret..<caret) }
  }

  func unmarkText() { marked = nil }

  func replace(_ range: UITextRange, withText text: String) {
    guard let range = range as? Span else { return }
    marked = nil
    put(text, over: range.range)
  }

  private func choose(_ range: Range<Int>) {
    guard let field, range != field.from..<field.to else { return }
    write { _ = mosaic_select($0, field.points(range.lowerBound), field.points(range.upperBound)) }
  }

  // What it reads.

  func text(in range: UITextRange) -> String? { (range as? Span).flatMap { field?.part($0.range) } }

  var selectedTextRange: UITextRange? {
    get { field.map { Span($0.from, $0.to) } }
    set { if let range = newValue as? Span { choose(range.range) } }
  }

  var markedTextRange: UITextRange? { marked.map { Span($0.lowerBound, $0.upperBound) } }
  var beginningOfDocument: UITextPosition { Place(0) }
  var endOfDocument: UITextPosition { Place(field?.count ?? 0) }

  private func at(_ position: UITextPosition) -> Int { (position as? Place)?.at ?? 0 }

  func textRange(from: UITextPosition, to: UITextPosition) -> UITextRange? { Span(at(from), at(to)) }

  func position(from position: UITextPosition, offset: Int) -> UITextPosition? {
    let place = at(position) + offset
    return (0...(field?.count ?? 0)).contains(place) ? Place(place) : nil
  }

  func position(from position: UITextPosition, in direction: UITextLayoutDirection, offset: Int) -> UITextPosition? {
    self.position(from: position, offset: isBack(direction) ? -offset : offset)
  }

  private func isBack(_ direction: UITextLayoutDirection) -> Bool { direction == .left || direction == .up }

  func compare(_ position: UITextPosition, to other: UITextPosition) -> ComparisonResult {
    let (one, two) = (at(position), at(other))
    return one < two ? .orderedAscending : one > two ? .orderedDescending : .orderedSame
  }

  func offset(from: UITextPosition, to: UITextPosition) -> Int { at(to) - at(from) }

  func position(within range: UITextRange, farthestIn direction: UITextLayoutDirection) -> UITextPosition? {
    isBack(direction) ? range.start : range.end
  }

  func characterRange(byExtending position: UITextPosition, in direction: UITextLayoutDirection) -> UITextRange? {
    isBack(direction) ? Span(0, at(position)) : Span(at(position), field?.count ?? 0)
  }

  func baseWritingDirection(for position: UITextPosition, in direction: UITextStorageDirection) -> NSWritingDirection { .natural }
  func setBaseWritingDirection(_ direction: NSWritingDirection, for range: UITextRange) {}

  // Where it is. The library only tells the place of the caret, beside which the system puts what belongs to the text.

  private var caret: CGRect { field?.caret ?? .zero }
  func firstRect(for range: UITextRange) -> CGRect { caret }
  func caretRect(for position: UITextPosition) -> CGRect { caret }
  func selectionRects(for range: UITextRange) -> [UITextSelectionRect] { [] }
  func closestPosition(to point: CGPoint) -> UITextPosition? { selectedTextRange?.end }
  func closestPosition(to point: CGPoint, within range: UITextRange) -> UITextPosition? { range.end }
  func characterRange(at point: CGPoint) -> UITextRange? { nil }

  // Which keyboard it is.

  var keyboardType: UIKeyboardType {
    get {
      switch field?.kind ?? "" {
      case "email": return .emailAddress
      case "url": return .URL
      case "phone": return .phonePad
      case "number", "one_time_code": return .numberPad
      case "decimal": return .decimalPad
      case "search": return .webSearch
      default: return .default
      }
    }
    set {}
  }

  var isSecureTextEntry: Bool {
    get { field?.isSecret ?? false }
    set {}
  }

  var autocapitalizationType: UITextAutocapitalizationType {
    get {
      switch field?.kind ?? "" {
      case "text": return .sentences
      case "name": return .words
      default: return .none
      }
    }
    set {}
  }

  var autocorrectionType: UITextAutocorrectionType {
    get { field?.kind == "text" || field?.kind == "search" ? .default : .no }
    set {}
  }

  var returnKeyType: UIReturnKeyType {
    get { field?.kind == "search" ? .search : .default }
    set {}
  }

  var textContentType: UITextContentType! {
    get {
      switch field?.kind ?? "" {
      case "email": return .emailAddress
      case "url": return .URL
      case "phone": return .telephoneNumber
      case "one_time_code": return .oneTimeCode
      case "password": return .password
      case "new_password": return .newPassword
      case "username": return .username
      case "name": return .name
      default: return nil
      }
    }
    set {}
  }
}
