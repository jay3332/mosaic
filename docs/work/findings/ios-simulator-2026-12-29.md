# Mosaic iOS Simulator Test Report

## Environment

- **Mosaic branch / commit:** `local/joined` @ `06137df2439f7a92d0c431c8c85ded3b58974762`
- **macOS:** `26.3.1` (`25D2128`)
- **Processor:** `arm64`
- **Xcode:** `26.6` (`17F113`)
- **Rust:** `rustup 1.29.1`, `rustc 1.98.1 (48a229cea 2026-09-01)`
- **Installed iOS runtimes:** `iOS 26.3 (23D8133)`, `iOS 26.5 (23F77)`
- **Simulators created/used (iOS 26.5):**
  - `Mosaic iPhone 17` (402×874 pt, Dynamic Island)
  - `Mosaic iPhone SE 3` (375×667 pt, Home button)
  - `Mosaic iPad A16`
- **Interaction driver:** Minimal hostless XCUITest runner (`~/mosaic-ios-test/xcuitest`) + `xcrun simctl` + `phone.py`
- **Existing check (`python3 -u crates/mosaic_cli/tests/examples/phone.py ios ~/mosaic-ios-test/phones`):** Passed for both `todo` (129.84 s, 5.1 MB) and `album` (2.58 s, 5.0 MB). Screenshots saved to `~/mosaic-ios-test/phones/ios-todo.png` and `~/mosaic-ios-test/phones/ios-album.png`.

Note: Initially `xcrun simctl list devices available` had runtimes installed (`iOS 26.3`, `iOS 26.5`) but zero created device instances, so the three simulators above were created locally with `xcrun simctl create` (no downloads required).

---

## App Matrix

| App | Builds (`mosaic build` + `xcodebuild`) | Starts | What works | What doesn't |
|---|---|---|---|---|
| `todo` | Yes (5.1 MB, 0.88 s rebuild) | Yes (1 transient `NSPOSIXErrorDomain code=3` on first launch after install; launched cleanly on retry) | Clean safe-area layout; `All`/`Open`/`Done` segments filter items; `Edit` opens inline field; `Hi` item persisted across `terminate()` + `launch()`; live dark mode; software keyboard starts to appear on headless `phone.py` and iPad A16; works on iPhone SE 3 & iPad A16 | XCUITest `typeText` fails with `Neither element nor any descendant has keyboard focus` even after tapping field; Dynamic Type XXL ignored (live & cold); `Edit`/`Delete` are 28×28 pt and 8 pt apart; `Clear done` is 28 pt tall; `Add` is 36 pt; `Segments` radios exposed as `Switch`; headings exposed as `Other` |
| `album` | Yes (5.0 MB) | Yes | Safe-area layout; shows error callout (`No internet connection` + `Try again` for unreachable `api.example.com`); live dark mode; `hi` was typed via hardware keyboard with clear `×` button visible | `SearchField` height is 24 pt (`identifier: 'input'`); `Try again` button is 28 pt tall; heading `Tracks` exposed as `Other`; live/loaded track list not tested (example endpoint unreachable) |
| `chat` | Yes | Yes | Clean bottom composer respecting home-bar safe area; live dark mode | `TextArea` is exposed to iOS as `TextField` (not `TextView`), height 20 pt, `identifier: 'input'`; `Send` button is 36 pt; blue focus ring shown at launch even with no on-screen keyboard; XCUITest couldn't find `TextView` or type into it |
| `settings` | Yes (5.2 MB, 2.14 s) | Yes (1 transient `NSPOSIXErrorDomain code=3` on first launch after install; launched cleanly on retry) | Vertical scrolling works (including drag starting on `Language` dropdown without opening it); `Notify me` disables `Weekly summary`; `Delete account` dialog opens & dismisses cleanly; `Language` dropdown renders CJK/accents cleanly; live dark mode; switches to 2-column grid in landscape & iPad; preserves scroll position across home/resume | Fast vertical drag starting on `Name` `TextField` still focused the field; Dynamic Type XXL ignored; `Language` dropdown shows gray hover/highlight stuck on `English`; `Select` exposed as `Other` (`identifier: 'choice'`); `RadioGroup` exposed as `Switch` (24 pt); `Slider` exposed as `Other` (24 pt); off-screen elements inside `Scroll` report `height: 0.0` |
| `sketch` | Yes | Yes | Drawing strokes works; ink color switching works; width slider dragging works; `Undo`/`Redo` both disabled on fresh launch and toggle properly after drawing/undoing; live dark mode (swaps default black ink dot to white); collapses to single top toolbar in landscape; works on iPhone SE 3 | **iPad A16 rendered a blank white screen 2 s after launch** (`ipad-sketch.png`, not re-captured later); ink swatches are 28×28 pt and exposed as `Switch`; `Undo`/`Redo` are 36×36 pt; `Width` slider exposed as `Other` |
| `pomodoro` | Yes | Yes | Crisp ring drawing; `Start` counts down accurately (`25:00` → `24:57` in 3 s); `Pause`, `Reset`, `Skip` (green Break `5:00`) all work; continues ticking in background & across home/resume; `Start`/`Reset`/`Skip` are 44 pt tall (`use Large`); live dark mode; works on iPhone SE 3 & iPad A16 | **Landscape clips `0 rounds finished` off-screen** and crowds `Break` badge near the top edge (no `Scroll` wrapper); timer readout (`role: .status`) exposed as `Other`; Dynamic Type XXL ignored |
| `plants` (custom) | Yes (5.0 MB, 1.70 s) | Yes | Passed `mosaic check` and `mosaic test` on first try; list, filter switch, progress bar color/animation (`blue` ↔ `green`), second screen via `Router()`, detail `Switch`, detail `Slider` (`7 days` → `18 days`), manual back button, live dark mode, iPhone SE 3 & iPad A16 all work | XCUITest `typeText` fails with `Neither element nor any descendant has keyboard focus`; Dynamic Type XXL ignored; no native navigation bar / back gesture; `Details` buttons (`use Small`) are 28 pt tall; switches are 24 pt; heading exposed as `Other` (`mosaic tree` reports `heading`); slider exposed as `Other` |

No iOS app crashes occurred during testing; `~/Library/Logs/DiagnosticReports` contained no `.ips` files for any tested iOS app.

---

## Problems (worst first)

### 1. Dynamic Type (`extra-extra-large`) is completely ignored (live and cold launch)
- **Apps:** All tested (`settings`, `todo`, `pomodoro`, `plants`, `sketch`, `chat`)
- **Steps:** Run `xcrun simctl ui booted content_size extra-extra-large` while `settings` is open; switch through `todo`, `pomodoro`, `plants`, `sketch`, `chat`. Then terminate and cold-launch `todo` while `content_size` is confirmed `extra-extra-large`.
- **Expected:** Text scales up to respect iOS Dynamic Type, both live and on cold launch.
- **What happened:** Zero text scaling occurred in any app, neither live nor after cold-launching `todo`.
- **How often:** Always (100% of apps and launches).
- **Screenshots:** `shots/appearance/settings-xxl-live.png`, `shots/appearance/todo-xxl.png`, `shots/appearance/pomodoro-xxl.png`, `shots/appearance/plants-xxl.png`, `shots/devices/iphone17-todo-xxl-cold.png`
- **Log:** `content_size now: extra-extra-large`

### 2. Accessibility roles, traits, and element frames on iOS do not match Mosaic's own tree
- **Apps:** All tested
- **Steps:** Run `mosaic tree` on `plants` and compare with XCUITest `app.debugDescription` on all 7 apps.
- **Expected:** Headings expose heading traits, radio buttons/segments expose button/tab/radio roles, sliders expose adjustable `Slider`, `Select` exposes button/picker, `TextArea` exposes `TextView`, `TextField` keeps its 36 pt bounds, and off-screen scroll items report non-zero bounds.
- **What happened:**
  - `Heading` (`To do`, `Settings`, `Profile`, `Look`, `Notifications`, `Account`, `Tracks`, `Plants`, `Monstera`, `Nothing here`) is exposed as `Other` — even though `mosaic tree` reports `Heading heading "Plants"`.
  - `Segments` (`All`/`Open`/`Done` in `todo`), `RadioGroup` (`Same as device`/`Light`/`Dark` in `settings`), and ink swatches (`Ink 1`..`Ink 5` in `sketch`) are all exposed as **`Switch`**.
  - `Slider` (`Text size` in `settings`, `Width` in `sketch`, `Watering interval` in `plants`) is exposed as **`Other`** (no adjustable slider role).
  - `Select` (`Language` in `settings`) is exposed as `Other` with `identifier: 'choice'`.
  - `TextArea` (`Message` in `chat`) is exposed as `TextField` (20 pt tall), not `TextView`.
  - Every `TextField`/`SearchField` shares the hardcoded `identifier: 'input'` and shrinks to 20–24 pt height on iOS (`mosaic tree` reports `321×36` for `Plants`).
  - Off-screen children inside `settings`'s `Scroll` (`Notify me`, `Weekly summary`, `Delete account`) report `height: 0.0` (`{{0.0, 0.0}, {0.0, 0.0}}`).
  - `pomodoro`'s `role: .status` timer readout (`Focus: 25:00 left`) is exposed as `Other`.
- **How often:** Always.
- **Logs / trees:** `shots/todo-iphone17/todo-tree-initial_*.txt`, `shots/inspect-settings/settings-tree_*.txt`, `shots/inspect-sketch/sketch-tree_*.txt`, `shots/inspect-chat/chat-tree-initial_*.txt` (and `shots/chat-interact/chat-tree-initial_*.txt`), `shots/inspect-plants/plants-tree_*.txt`, `shots/plants-details/plants-d2-tree_*.txt`.

### 3. XCUITest text entry fails with "no keyboard focus" and software keyboard stays off-screen when Simulator GUI is attached
- **Apps:** `todo`, `chat`, `plants` (and observed typing did work via Mac hardware keyboard in `todo`/`album`)
- **Steps:** Launch `todo` (which has `autofocus: true`) or `plants`; tap the `TextField`; call `tf.typeText("Buy milk")` or `app.typeText("Fern")`.
- **Expected:** Tapping a `TextField` gives the accessibility element real UIKit keyboard focus and allows programmatic typing / software keyboard interaction.
- **What happened:** Visual blue focus ring and blinking cursor appeared, and `app.keyboards.count` was `1`, **but** the keyboard frame was off-screen (`(0.0, 952.0, 402.0, 233.0)` on an 874 pt screen), and both `tf.typeText(...)` and `app.typeText(...)` failed with:
  `Failed to synthesize event: Neither element nor any descendant has keyboard focus.`
  Note: On headless `phone.py` (`ios-todo.png`), iPhone SE 3 (`se3-todo.png`), and iPad A16 (`ipad-todo.png`), the software keyboard *did* appear on screen. Manual typing via hardware keyboard also worked (observed `"Hi"` in `todo` and `"hi"` in `album`).
- **How often:** Always via XCUITest (3/3 apps tested).
- **Screenshots / logs:** `shots/todo-iphone17/todo-keyboard-info_*.txt` (`keyboards=1 firstFrame=(0.0, 952.0, 402.0, 233.0)`), `shots/todo-interact/todo-02-after-tap_*.png`, `shots/todo-interact/Complete Issue Description.txt`, `shots/plants-interact/Complete Issue Description.txt`.

### 4. `sketch` rendered a blank white screen on iPad A16
- **App:** `sketch`
- **Steps:** On `Mosaic iPad A16` (iOS 26.5), install `sketch.app`, run `xcrun simctl launch`, wait 2 s, capture screenshot.
- **Expected:** Toolbar, canvas (`Draw something`), and width slider appear.
- **What happened:** Completely blank white screen (only the status bar rendered).
- **How often:** Observed once (1/1 iPad launch; did not re-capture after waiting longer).
- **Screenshot:** `shots/devices/ipad-sketch.png`

### 5. `pomodoro` clips content in landscape on iPhone 17
- **App:** `pomodoro`
- **Steps:** Launch `pomodoro` on `Mosaic iPhone 17`, rotate to `landscapeLeft` or `landscapeRight`.
- **Expected:** All content (`Break` badge, ring, buttons, `0 rounds finished`) fits or scrolls.
- **What happened:** Because `pomodoro.mos` has no `Scroll` wrapper and a `260px` minimum ring height, `0 rounds finished` is pushed completely off the bottom edge and the `Break` badge sits very close to the top edge.
- **How often:** Always in landscape.
- **Screenshot:** `shots/pomodoro-rotate/pomodoro-landscape-left_*.png`

### 6. Controls across apps are smaller than Apple's 44×44 pt minimum tap target
- **Apps:** All except `pomodoro`'s `use Large` buttons
- **Measured accessibility frames (iPhone 17):**
  - `todo` `Edit` (pencil) & `Delete` (trash): **28×28 pt**, only **8 pt apart** (`x=314` vs `x=350`) — easy to fat-finger Delete when aiming for Edit.
  - `todo` `Clear done`: **28 pt tall**.
  - `plants` `Details` (`use Small`): **28 pt tall**.
  - `album` `Try again`: **28 pt tall**.
  - `sketch` ink swatches: **28×28 pt**.
  - `sketch` `Undo` / `Redo`: **36×36 pt**.
  - `todo` `Add`, `settings` `Save` / `Delete account`, `chat` `Send`, `plants` `Add` / `All plants`: **36 pt tall**.
  - `Switch`, `RadioGroup`, `Slider`, `TextField`/`SearchField` accessibility frames: **20–24 pt tall** (though `settings` `Notify me` switch row spans `66 pt` tall).
- **How often:** Always.
- **Logs:** `shots/todo-buttons/todo-b-log_*.txt`, `shots/settings-interact/settings-log_*.txt`, `shots/inspect-*/*-tree_*.txt`.

### 7. Fast vertical drag starting on `Name` text field in `settings` still focused the field
- **App:** `settings`
- **Steps:** Start a fast downward drag at normalized `(0.5, 0.3)` (inside the `Name` `TextField`) to `(0.5, 0.85)`.
- **Expected:** A press that becomes a scroll cancels field focus/activation.
- **What happened:** The `Name` `TextField` gained focus (blue ring + vertical cursor visible). By contrast, starting a drag on the `Language` dropdown cleanly scrolled without opening the menu.
- **How often:** Observed on `settings` scroll-bounce test (1/1).
- **Screenshot:** `shots/settings-scroll/scroll-bounce-top_*.png`

### 8. Transient `NSPOSIXErrorDomain code=3 (No such process)` on first launch after `simctl install`
- **Apps:** `todo`, `settings`
- **Steps:** Immediately after `xcrun simctl install` in the batch loop, run `xcrun simctl launch`.
- **Expected:** App launches and returns a PID.
- **What happened:** First launch failed with:
  ```
  An error was encountered processing the command (domain=NSPOSIXErrorDomain, code=3):
  Simulator device failed to launch app.todo.
  No such process
  Underlying error (domain=NSPOSIXErrorDomain, code=3):
  	Application launch for 'app.todo' did not return a process handle nor launch error.
  	No such process
  ```
  Same error for `app.settings`. Retrying `xcrun simctl launch` moments later succeeded with no crash report generated.
- **How often:** 2/6 apps during the initial install-and-launch loop.
- **Logs:** `~/mosaic-ios-test/build-logs/todo.log`, `~/mosaic-ios-test/build-logs/settings.log`.

### 9. Desktop-styled controls and minor visual giveaways (does it feel like an iPhone app?)
It feels very clean and responsive, **but unmistakably like a web/desktop app rendered inside an iOS shell**, not a native iOS app:
- **Focus rings:** `TextField` shows a thick blue CSS-style focus outline (even on `todo` and `chat` at launch).
- **Buttons:** Flat bordered rectangles with desktop sizing (36 pt / 28 pt), not native iOS rounded/capsule/glass controls.
- **`Select` dropdown:** Opens as a floating desktop popover menu with a stuck gray hover highlight on the first item (`English`) (`shots/settings-interact/settings-08-select-open_*.png`), rather than a native iOS menu/picker sheet.
- **`Dialog`:** Centered web-style white card with right-aligned `Cancel` / `Delete` buttons rather than a native iOS alert or action sheet (`shots/settings-interact/settings-05-delete-dialog_*.png`).
- **Navigation (`Router`):** No native iOS navigation bar, swipe-back edge gesture, or back button — you must draw your own back button in page content.
- **Switches & Sliders:** Custom-drawn ovals/circles smaller than `UISwitch` / `UISlider` thumb sizes.
- **Keyboard auto-focus on launch:** `todo` (`autofocus: true`) immediately pops the software keyboard on launch, covering roughly half of the iPhone SE 3 screen (`shots/devices/se3-todo.png`).
- **Scroll indicator:** Thin desktop-style gray scrollbar thumb on the right edge (`shots/settings-scroll/scroll-stopped-mid_*.png`); no rubber-band bounce past top was captured.
- **Custom app note (`plants`):** `Slider` uses `float` bounds (`low: 1.0, high: 21.0`), requiring `float(p.water_days)` and `v.round()`.
- **Minor `todo` polish:** In the `Open` tab empty state, `Clear done` sits disconnected beneath `Nothing here` (`shots/todo-buttons/todo-b2-open_*.png`).

---

## Custom App (Step 5)

- **File:** `~/mosaic-ios-test/my-app/src/main.mos` (167 lines) + `~/mosaic-ios-test/my-app/mosaic.toml`
- **Includes:** list (`for plant in shown key plant.id`), second screen (`Router()` with `route "/" => PlantList()` and `route "/plant/:id" => PlantDetail(id: route.id)`), `TextField` (`New plant` + `Care notes`), `Switch` (`Needs water only`, per-row toggle, detail toggle), `Slider` (`Watering interval` 1–21 days), animation (`animate: motion.settle` on progress bar and rows, `enter: .expand, exit: .expand`), and a `test` block.
- **Results:**
  - `mosaic check`: `no problems in plants, 1 file` (first try)
  - `mosaic test`: `1 test passed in plants, 1 file, 0.01 s` (first try)
  - `mosaic build --target ios`: `Plants-ios 5.0 MB` in `1.70 s`
  - `xcodebuild` + install + launch: succeeded cleanly.
- **What misled or surprised from the guide:**
  1. The guide says library components expose proper accessibility roles, which holds in `mosaic tree` (`Heading heading "Plants"`, `TextField` height `36`), **but does not survive to iOS** (headings become `Other`, `TextField` shrinks to `24 pt`, `Switch`/`Slider`/`Radio` mismatch).
  2. Chapter 12 (`Screens`) documents `Router()` and `Link` well, but gives no hint that mobile apps get no built-in back button, navigation bar, or edge-swipe back gesture.
  3. Default `control.height` (36 pt) and `use Small` (28 pt) look fine in desktop screenshots in the guide, with no note that they fall below iOS's 44 pt touch-target minimum.
  4. `Slider` required `float` conversions for integer day counts (no integer slider shown in chapters 1–9).

```mosaic
// Relevant excerpt from my-app/src/main.mos (full file at ~/mosaic-ios-test/my-app/src/main.mos)
app Plants {
  title = "Plants"
  route "/" => PlantList()
  route "/plant/:id" => PlantDetail(id: route.id)
  route "/*rest" => PlantList()
  window Main(title: "Plants", width: 420px, height: 780px) {
    Router()
  }
}

component PlantDetail {
  property id: string
  consume garden, router
  computed plant = garden.plants.find(p => "${p.id}" == id)
  // Manual back button needed on iOS:
  // Button(use Quiet, icon: .arrow_back, on click => router.back()) { "All plants" }
  // Slider requires float bounds:
  // Slider(label: "Watering interval", low: 1.0, high: 21.0, value: float(p.water_days),
  //        name: v => "${v.round()} days", on change(v) => garden.set_interval(p.id, v.round()))
}
```

---

## Not Tried

- **Software keyboard UX by hand** (because Simulator GUI was attached with hardware keyboard connected, and XCUITest could not type into the custom accessibility proxy):
  - Autocorrect / predictive text bar behavior
  - Emoji keyboard picker input
  - Accent popup by long-pressing a key
  - Text selection handles, copy, and paste
  - Dismissing the keyboard (swipe down / tapping outside / Return key)
  - Whether the software keyboard overlaps `chat`'s bottom composer or `settings`'s lower text fields when open
- **`album` live track list & filtering** (example fetches from unreachable `https://api.example.com/albums/1/tracks`)
- **`chat` streaming assistant reply** (blocked by XCUITest `typeText` failure)
- **`todo` adding/deleting/editing/persisting items typed during this run** (persistence *was* verified for the existing `"Hi"` item across terminate + relaunch; adding new items via XCUITest failed due to keyboard focus error)
- **`sketch` on iPad after waiting longer than 2 s** (to check whether the blank screen was slow initialization or a permanent render issue)
- **Accessibility Inspector GUI** in Xcode (used XCUITest's accessibility snapshot / `debugDescription` instead, which inspects the same UIKit accessibility tree)
- **Scroll inertia/momentum feel by finger**, rubber-band bounce strength, and haptics/feel (Simulator + XCUITest cannot judge physical feel or haptics)
- **iOS VoiceOver speech output** by ear
