# Sonner

Toasts that stack up in depth, open while the pointer is over them, can be swiped away, change from loading to success in place, and stop their time while somebody looks at them. It is a small library, `src/toaster.mos` and `src/state.mos`, with a page on which every kind can be tried.

```mosaic
import look.{ToastLook}
import state.{toast}
import toaster.{Toaster}
import std.ui.{Button}

theme Paper: ToastLook {
  look { hue = 140.0 }
}

app Notes {
  theme = Paper
  window Main {
    Toaster(position: .top_center, rich_colors: true) { Page() }
  }
}

component Page {
  consume toast
  Button(on click => toast.success("Saved", t => t.with(description: "Just now"))) { "Save" }
}
```

## Where it comes from

- Original: [sonner](https://github.com/emilkowalski/sonner), commit `0d32cb4` of 21 December 2026, written in TypeScript and CSS for React.
- Author: Emil Kowalski
- License: MIT, see [`LICENSE`](LICENSE).

## Lines

| | Lines of code | Characters |
| --- | --: | --: |
| `src` of the original: TypeScript and CSS | 1,897 | 53,763 |
| The library here, without tests | 927 | 25,943 |
| The original's test pages | 555 | 11,255 |
| `main.mos`, `demo.mos`, `samples.mos` | 289 | 8,381 |
| The original's tests | 431 | 20,713 |
| Tests here, with the small components and functions that they need | 874 | 30,227 |

Counted the same way on both sides: no blank lines and no comments, and characters without indentation. Some of the difference comes from what was left out, see below.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| the global `toast()` and `class Observer` in `state.ts` | the service `toast` in `state.mos` | Components read the state of a service directly. So there are no subscribers, and nothing has to be played again for a `Toaster` that comes later. |
| `toast.success(title, { description })` | `toast.success(title, t => t.with(description: …))` | Merging objects became a function from the old toast to the new one. What isn't mentioned stays, and `none` clears. |
| `toasts`, `dismissedToasts`, `pendingDismissals`, and `delete` | `Store` in `store.mos`, with one `Phase` for each entry | A toast is open, closing or gone. It can't be two of these. |
| `updateToastList` with its keys | `Entry.key` and `Entry.version` | The key says that it is another toast, the version that it has changed. |
| `toast.promise(promise, { loading, success, error, finally })` | `toast.promise(work, loading: …)`, and `Ending` | The work says itself how it has ended, with a `match` on its own result. There are no exceptions to catch, and no guessing what a value is. |
| `toast.message` | `toast.show` | `toast()` and `toast.message()` are the same in the original. |
| `useSonner()`, `getToasts()`, `getHistory()` | `toast.entries`, `toast.active`, `toast.history` | A component that reads them is updated. No hook is needed. |
| `event.preventDefault()` in the function of a button | `keeps_open: true` in its `Action` | A function that runs has no event to stop. So it is said beforehand, and `cancel` can have it too. |
| `toastOptions` of the `Toaster` | `lifetime`, `close_button`, `close_label` of the `Toaster` | There is one place for each setting. |
| `remainingTime` and two refs with times | `Countdown` in `countdown.mos` | A value with `start`, `pause` and `set`, tested without a clock. |
| the effect with `setTimeout` | one `watch` with `clock.sleep` in `card.mos` | When something changes, the watch is cancelled by itself. |
| `onPointerMove`, `getDampening`, `SWIPE_THRESHOLD` | `Swipe` in `swipe.mos` | The numbers are the same, with one more: a quick swipe has to go more than 10px, see below. Only `follow` in `card.mos` knows about pointers. |
| `--offset`, `--lift`, `--scale`, `--front-toast-height` | `Stack.place` in `stack.mos` | One function from the heights to the place of each toast. In the CSS this is spread over many rules. |
| `[data-removed]`, `[data-swipe-out]` and four `@keyframes` | `Stack.way_out`, and `exit` in `card.mos` | A view that leaves is the language's business. No flag and no timeout of 200ms are needed. |
| `useLayoutEffect` that sets `height: auto` and measures | `on resize` in `face.mos` | The contents report their height whenever it changes, also when a font or the window does. They have to have a height of their own (`.hug`), or they report the one that the stack gives them. |
| `styles.css` with light and dark variables | `theme ToastLook` in `look.mos` | Colors, times and letters are tokens. The theme of the app extends this one, and can change them. |
| `position: fixed` and `z-index` | a `Layer` for each place, in `list.mos` | Layers are in front of everything that isn't in one. |
| `lastFocusedElementRef`, `onFocus`, `onBlur`, the listener for Escape | an empty `Layer` with `on dismiss` in `toaster.mos` | A layer that takes the focus gives it back, and knows Escape and presses outside. |
| `left`, `right`, `dir`, `getDocumentDirection` | `start` and `end` | Layout and drags are mirrored already where people read from right to left. |
| `test/src/app/page.tsx` | `demo.mos` and `samples.mos` | The settings are controls on the page, and not parts of the address. The tests press the same buttons as people. |

## Which part of the feeling can't be said

This is the part of the original that people know it for, so here is each place with its CSS.

**The time doesn't stop while the window is hidden.** The original pauses all toasts in a tab that nobody sees (`document.hidden`). A program in Mosaic can't know this yet. Here a toast goes after its time, also if the user was somewhere else.

**The bars of the spinner don't fade.** In the original, twelve bars stand still, and light runs through them:

```css
.sonner-loading-bar { animation: sonner-spin 1.2s linear infinite; }
.sonner-loading-bar:nth-child(2) { animation-delay: -1.1s; transform: rotate(30deg) translate(146%); }
@keyframes sonner-spin { 0% { opacity: 1; } 100% { opacity: 0.15; } }
```

The motion that can repeat in Mosaic is `enter`. It goes from another look to the usual one, and can't be stronger than that. So a bar could light up slowly and go out at once, and not the other way round. And each bar would have to begin somewhere in the middle, and the specification doesn't say what a negative delay does. So here twelve bars from faint to strong are one drawing, and it turns once in 1.2s. In a picture that stands still they look the same. In motion the original seems to tick, and this one glides.

**A view has one motion for everything about it.** The original gives each property its own:

```css
transition: transform 400ms, opacity 400ms, height 400ms, box-shadow 200ms;
/* and when a toast leaves from behind the others: */
transition: transform 500ms, opacity 200ms;
```

Here two boxes stand in each other: one moves, the other one fades. That gives the same picture. The shadow changes with the rest. Only the ring of the focus was meant with its 200ms, and that belongs to the system here.

**Distances in parts of the view.** `translateY(100%)` is the toast's own height, and CSS knows it before the first frame. Here a distance is a number of pixels, so the height has to be measured first. A new toast is there for one frame before it moves, and `opacity: 0%` hides it.

**Toasts that can't be seen are still there for the pointer.** The original has `opacity: 0; pointer-events: none`. There is nothing like the second one. So the hidden toasts are disabled, and wait exactly behind the last one that can be seen, where the pointer reaches that one first. In the original they stand further back, and Tab goes through them.

**Interrupting a motion.** A swipe that is let go too early, or a stack that opens while it closes, goes on from where it is. Both sides say this. The original relies on CSS, where a motion that is turned round halfway also takes less time. The specification of Mosaic gives it the full time.

**What nobody has felt yet.** The places, sizes and times come from the CSS, and tests compare the numbers. In pictures the toasts look right, alone, stacked and open. Whether they feel the same in the hand is not known.

## What was left out, and what is different

**Left out**

- `className`, `classNames`, `style`, `unstyled` and the styles for single buttons. There are no classes. Colors, times and letters are changed in the theme of the app, and a toast that looks quite different is made with `toast.custom`.
- What `toast.promise` guesses from a result: a response with an HTTP status that isn't good and an `Error` count as failed, and a React element is shown. The texts for the end can't be loaded later either. The work gives an `Ending`, and does all of this itself if it needs it. `finally` and `unwrap()` are lines in the work too.
- `testId`. Tests find toasts by role and label, or by an `id` in a custom toast.
- Buttons that are views (`action: <Button />`). The function `detail` can put any view into the description, and `toast.custom` any view in place of the toast.
- The check for selected text during a swipe. A drag here never selects.
- Offsets as texts, such as `"2rem"` or `"10%"`. They are pixels here.
- `dir`. A `Toaster` can't have another direction than its window.

**Different, because it isn't possible otherwise**

- *The hotkey* works while the focus is in the app that stands inside of the `Toaster`, or in one of its toasts. If nothing has the focus, it works only if the `Toaster` is the outermost view of the window. In a dialog it doesn't. For this reason the `Toaster` stands around the app, and not next to it. The original listens to the whole page.
- *Alt and T* is recognized by what it types: "t", or "†" with the Option key of a Mac. The original looks at the key itself, so there it works on every keyboard. Here other keyboards may need their own `Hotkey`. While somebody types in a text field on a Mac, "†" is typed there, and nothing opens.
- *The focus* isn't given back when a toast goes that had it, for example after Enter on one of its buttons. Then nothing has the focus, and Tab goes on from there. A program can't ask what had the focus before. After the hotkey a layer of its own has the focus, and gives it back when the stack closes. But who has gone on from there to a toast with Tab has left that layer.
- *Dialogs.* The layer that is made last is in front. So a dialog that opens later covers the toasts. The original has `z-index: 999999999`.
- *The theme of the app* has to extend `ToastLook`, because each token that is used needs a value in it. The original brings its own CSS. Dark toasts in a light app have the theme `dark_look`, and light ones in a dark app `light_look`. Custom toasts have it there too, and lose the colors of the app.
- *The regions for screen readers.* In the original there is one around all places. Here each place has its own. The one of the `Toaster`'s own place is always there, the others only while they have toasts. A screen reader may miss the first toast in another place.

**Different on purpose**

- *Ids* are texts. Without one, a toast gets "#1", "#2" and so on. Numbers aren't possible.
- *A custom toast* shows only its view. In the original, a description, buttons and an icon can stand next to it, without any style. On both sides it stays custom when it is changed later. Here `t.with(body: none)` makes it a usual one.
- *A custom toast that is narrower than 356px* stands at the side of the window that its place names, or in the middle. In the original it begins where a wide one would.
- *Colors.* The texts of the light rich colors are a little darker. The original's have a contrast of 3.08 to 4.35 to 1 with their background. Here all have at least 4.5 to 1.
- *`invert`* gives a toast the other look as a whole. In the original, only the colors of the box and the title change, so a light `Toaster` shows a dark gray description on black.
- *The height of a closed stack* is that of the newest toast in the same place. The original takes the newest one of all places.
- *When a toast leaves*, the next one comes forward at once, and the one that leaves finishes its motion. In the original, it is taken away after 200ms, although its motion is 400ms or 500ms long.
- *The same id again:* the old toast still leaves while the new one comes. In the original it disappears at once.
- *A stack opened by the hotkey* closes with a press outside too, and gives the focus back then. In the original it closes only with Escape, when a pointer has been over it and left, or when at most one toast is left.
- *The history* is cut to 100 toasts also when one goes. In the original, that happens only when one comes.
- *`theme="system"`* became `shade: .app`. The toasts follow the light or dark theme of the app, which usually follows the system.
- *The hotkey* needs exactly its modifiers. In the original, Ctrl+Alt+T opens the stack too.
- *The close button and `cancel` of a toast that can't be dismissed* are disabled. In the original they can be pressed, and nothing happens.
- *A swipe can start on a button.* A press that moves less than 3px with a mouse, or 10px with a finger, clicks it. So that a hand that slips doesn't throw the toast away, a quick swipe has to go more than 10px. In the original a button isn't a place to swipe from, and elsewhere a few pixels are enough if they are quick.
- *`dismissible: false`* stays when the toast is changed, like everything else. In the original it is forgotten: after the second change the toast can be dismissed.
- *A press on a toast that can't be dismissed* doesn't stop its time. In the original it does if it hits the text.
- *The hotkey without any toasts* does nothing. In the original the stack then counts as open, until a toast comes.
- *`offset`* has all four sides. `Insets(top: 8px)` leaves 0px for the others, and in the original they keep their 24px or 16px. `Insets.all(24px).with(top: 8px)` does that. In the middle of a wide window, the sides count too if they differ.
- *A toast that names the same place as its `Toaster`* stands in one stack with the others. In the original they are painted over each other there, because the heights are counted apart.
- *In narrow windows* the width is what both offsets leave. The original counts with the left one twice.
- *With reduced motion*, toasts still fade, and nothing moves. In the original, nothing changes gradually at all.

**The same, although one may expect something else**

- A loading toast can't be swiped away and has no close button, but `toast.dismiss` closes it.
- A swipe in a direction that isn't allowed moves the toast a little and more and more slowly, and never closes it, however fast it is.
- All places open together, although the pointer is over one of them.
- `dismissed` isn't called after a press on `action` or `cancel`.
- When a toast is changed, its time starts again.
- A lifetime of 0 counts as none given.

## What it does more than the toasts of the library

`std/ui` has `toasts.show("Saved")` and the component `Toasts`. They show a row of short messages at the bottom, each with a tone and at most one button, for 4 or 8 seconds. That is enough for many programs. This one has in addition: titles with descriptions, icons and views of one's own, updates by id, promises, the stack, swipes, a time that stops, six places, several toasters, a close button, callbacks, the hotkey, and colors for each kind. It doesn't use anything of the other one.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

There are 97 tests, and 96 of them pass. 52 only call functions. They cover `toast.mos`, `store.mos`, `countdown.mos`, `swipe.mos`, `stack.mos`, the parts of `look.mos` that calculate, and the comparison of the hotkey. The other 45, in `basic.mos`, `updates.mos` and `more.mos`, render a `Toaster` with a clock that they move themselves. They press the buttons of the page, swipe, move the pointer over the stack, wait, and open the stack with a hotkey.

The one that **doesn't pass** is "ReactNode description is rendered". It is right, and so is the program. But Mosaic's engine confuses a function such as `() => Text("…")` in a component with the view that it makes, and stops when it is called.

The page was painted and used with a small program around Mosaic's own engine, until `mosaic run` and `mosaic render` are there, at 1280 and 390 px, light and dark: the stack, closed and open under the pointer, all kinds in both sets of colors, buttons in a toast, a promise from loading to success, a high toast, and three places at once. All of them are right. Two things don't work there yet, both in the engine: "A view as description" stops the program, and a toaster with another look than the page has the one of the page. The swipe and the focus were only tried in the tests.

Most of the tests that render have the names of the original's tests. These of the original have no counterpart:

- those about styles, classes, `testId` and the direction, for the reasons above,
- those about the theme and the custom icon in a promise, because a test can't ask for a color, or which icon is shown,
- "return focus to the previous focused element", see above,
- "description fills the width of the toast", which follows from `fill: true` in `face.mos`,
- "cancel button dismisses the custom toast with empty id". That an empty id counts as none is tested in `store.mos`,
- "handle toast promise rejections" and "promise toast with Error object rejection", because a promise that fails is an `Ending` like any other. "promise toast with extended error configuration" is the test for it.

The original was read, and not run. The four icons were compared with the original's by calculation, at 9,409 points each: the same points are filled, although the rule for holes is another one.

## Worth reading

- `Stack` in [`src/stack.mos`](src/stack.mos): the whole look of the stack as numbers. What the CSS does with variables in many rules is one function, with tests that say what one should see.
- `ToastCard` in [`src/card.mos`](src/card.mos): a view that comes, moves, follows a finger, and leaves in three ways, with one `watch` for its time.
- `Store.put` in [`src/store.mos`](src/store.mos): the same id can mean a change, a second thought or a new toast. An enum keeps these apart.
