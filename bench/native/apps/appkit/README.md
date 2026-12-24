# AppKit, and how the Apple toolkits are measured

Three programs with AppKit: a counter, a to-do list, and 10,000 rows with a filter. The same ones with SwiftUI are in [`../swiftui`](../swiftui). What measures both is in [`shared`](shared).

The scripts here compare these two with each other. [`run.mjs`](../../README.md) compares them with other toolkits, and uses the same programs, the same probe and the same input.

```sh
node shared/check.mjs     # builds, and tries whether the programs do what they should. Half a minute
node shared/measure.mjs   # builds and measures. One and a half minutes
```

It needs a Mac with Apple's processor, macOS 15, Swift 6 (Xcode or its command line tools) and Node 22. Nothing is installed, there is no Xcode project, and no permission for accessibility or for recording the screen is asked for. The results are printed, and written to `results.json` with everything that belongs to them. Names of toolkits and programs limit what is done: `node shared/measure.mjs swiftui rows`. `--no-build` takes what is built, `--rounds 20` starts each program more often, `--keep file` writes somewhere else.

No numbers are in here yet. They count once they were taken three times on a computer that nobody uses, and `measure.mjs` says `Not valid` when that wasn't so.

## Programs

All windows are 800 by 600 points without the title bar, and use the controls, the font and the colors of the system.

| | |
| --- | --- |
| `counter` | A number, a button that takes one off and is disabled at 0, and one that adds one |
| `todo` | The to-do list of [`bench/web`](../../../web): add, toggle, filter, edit, delete, clear |
| `rows` | 10,000 rows, 32 points high, with a number and a label from the generator of `bench/web`. The filter keeps the labels that contain the text, in small letters. "54 of 10000" says how many there are, and the list goes back to its first row |

They are written the way that the toolkit is meant to be used. For the rows this is a view-based `NSTableView` that uses its cells again. After a change of the filter, the cells that are there get new texts: `reloadData` would make all of them anew.

`check.mjs` does the steps of `bench/web/programs.mjs` in both versions, with events of the mouse and the keyboard, and compares what the window says after each one with what it should say. `--pictures folder` also writes a picture of the window after each step. Two things differ from the web, because windows are like that: a click on a text doesn't end editing, one into another field does; and a check box in AppKit is clicked on its box or its text, not beside it.

## The probe

The programs know nothing of being measured. [`shared/probe.m`](shared/probe.m) is linked into a second copy of each, the same for both toolkits, and starts, types and scrolls when `BENCH` is in the environment. It is in the same process, so it can send events to its own window without asking anybody.

It also sees to it that the conditions are the same every time: the window has its size and its place on the first display, floats above others, can't be resized (so managers of windows leave it alone), is light, doesn't take the keyboard or the pointer from you, and nothing is restored from last time. A program that was covered, had another size, or got the keyboard after all, gives a result that isn't valid.

`BENCH=start`, `idle`, `scroll`, `type` and `steps` are described at the top of `probe.m`. Each prints lines that begin with `bench ` and go on with JSON.

## What the numbers are

| | How it is taken | Why |
| --- | --- | --- |
| **Size** | All files in the `.app`, and the program in it alone. Built with `-O`, for arm64, without symbols, signed, without the probe | It is what somebody downloads. AppKit, SwiftUI and Swift's library are part of macOS and aren't counted. A toolkit that brings its own has to count it |
| **First frame** | From the moment at which the kernel made the process until the frame with everything in it was handed to the window server. The probe looks at all layers each time that the main thread is done, and takes the last time that something changed, once nothing has changed for 0.3 s | Half a window isn't a start. That the frame is complete was checked by comparing its picture with a later one. Until it is on the display, one or two refreshes more pass, for every toolkit the same |
| **Its CPU time** | Processor time of the whole process until then | It says less about what else was going on |
| **Memory** | `phys_footprint`, asked of the kernel from outside, 8 s after the start, and 2 s after scrolling | This is what Activity Monitor shows. It has compressed memory and memory for the graphics card in it, and leaves out what is shared with other programs, such as the code of AppKit. `ps` counts that for each of them |
| **Idle** | Processor time from outside during 5 s, beginning 3 s after the start, and how often the processor was woken up. All programs are open at the same time | No field has the keyboard, so no caret blinks |
| **A key** | "red chair" is typed into the filter and deleted again, three times, ten keys a second. The time is what the main thread did from one key to the next, with everything that it put off | From 10,000 rows down to 54 and back, so there are easy and hard ones |
| **A frame of scrolling** | One event of the wheel at each refresh of the display, 100 points each, 600 times. The time is again what the main thread did from one to the next | The same way for both, whatever they do per frame, about three new rows each time |
| **Late frames** | Refreshes that came more than half an interval late | This is what one sees |

For keys and frames there are two times. *Main thread* is wall time while it was awake, so a busy computer makes it longer. *All threads* is processor time of the whole process, which catches a toolkit that draws in threads of its own. What the window server does for a program is in neither. On a display with 120 Hz, a frame has 8.3 ms.

Both get the same input through the same functions: keys through the window, the wheel through the scroll view. `measure.mjs` compares how many rows were shown after each key and how far the list went, and says so if they differ.

Programs take turns in random order. The first start of each fills the system's caches and doesn't count, so these are starts of a program that ran before. Tables show medians, 95 % and the most.
