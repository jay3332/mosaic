# From the ninth machine: what needs a decision, and what changes for programs

Status: working
Updated: 2026-12-30 06:07 UTC
Paths: none

Each question has the answer that is built now or that I recommend. If you write nothing, it stays like that.

## Decisions

All were answered on 30 December.

**The way we work**

1. May each machine have four test runs at a time instead of two? About a dozen wait most of the day. *Now: two.* **Answered: four for each machine, as long as no computer is overloaded, above all the one with the graphics card.**
2. `jay3332/mosaic-packages` with a folder `packages` has to be made by you, for `mosaic search` and `mosaic add`. Are the name and the place right? **Answered: it exists now. For 1.0, the list and the packages should be served by themselves, on a domain of Mosaic. That gets a design.**
3. The accessibility checks of `mosaic audit` should be read once by somebody who does audits for a living. **Answered: yes, and the command should print a technical summary for developers and agents.**
4. Which of the old branches can go? See the last section. **Answered: we decide. Those that nobody needs go.**

**The language**

5. `language = "2027"` in a package (row 9 of [reach.md](../../design/reach.md)) clashes with `language = "de"` for translations. *Recommended: another key, such as `edition`.* **Answered: `edition`.**
6. A component whose outermost view is `provide … { children }` needs a `Column` around `children`. Is that wanted? *Now: yes.* **Answered: yes.**
7. Facts about fields of a type now hold in more places, and facts about parameters no longer hold in handlers of views that a function makes (chapter 4). Is the more precise rule welcome? *Now: yes.* **Answered: we decide: the more precise rule stays.**
8. A warning whose code also belongs to an error can't be allowed. The same goes for `link.broken` in a release build. *Now: neither can.* **Answered: we decide: neither can be allowed.**

**The library**

9. Long tables cost each program with a `Table` about 5 kB more on the web, packed. *Now: all of them. The other way is a component of its own.* **Answered: we decide, but pages have to compete in size with React and the like, and nothing that isn't needed may be there. So the compiler leaves out what a table doesn't use (`local/table-size`).**
10. Should `Button`, `Badge` and `Switch` never break their label because of a long text beside them (`min_width: .hug`)? A `max_width` would lose against it. *Now: no.* **Answered: we decide, if it's the same everywhere and documented: they may break, all in the same way, and the guide says how to keep one in one line.**
11. In a `TimeField`, Down opens the list and Up does nothing. *Now: so.* **Answered: we decide: Up opens the list, too.**
12. May a range in a `DateRangeField` go over days that can't be chosen? Should opening one `SwipeRow` close the others? Should each `Popover` close when Tab leads out of it? *Now: yes, no, no.* **Answered: yes, but a program can switch it off; no, but a program can change it if that's small; no.**
13. May a `Bar` lose its flexible field and its middle? *Now: they stay.* **Answered: we decide: they stay.**
14. Phones that tap, speech, gamepads, location, `secrets` and messages with buttons have been tried with stand-ins and emulators, never on a device. Could you try `examples` on your phone once a build is there? *Until then the documentation says so.* **Answered: later.**
15. On Windows and Linux, `secrets` protects from other people and from a stolen disk, but not from other programs of the same person. *Recommended: keep it and say it in the guide, as now.* **Answered: we decide, if it's documented: it stays.**
16. After `secrets.set`, `print` shows the text on a page, and `•••` everywhere else. *Now: an exception for pages in the specification.* **Answered: we decide: the exception stays.**

**Web**

17. Web components: always a shadow root (*yes*), may the page change colors inside (*not at first*), does dark mode follow the page or the system (*the page*), which React (*19 and newer*), does the frame stay in the guide (*as the second way*). The first step is being built with these answers. **Answered: we decide: as recommended.**
18. On pages, labels of keys follow the visitor's system. *Now: yes.* **Answered: we decide: they follow the visitor's system.**

**Examples**

19. Programs that rebuild others keep the pale colors of the original, although some are too weak to read well (`glow`: 16 of 25 findings). *Now: they keep them.* **Answered: we decide: they keep them.**

## What programs have to change

| Before | Now |
| --- | --- |
| `on scroll` of a `Scroll` | `on change` |
| `List.move` | `List.place` |
| `on drop(items)` | `on drop(items: List<Card>)`, with a type |
| Files over a view set `hovered` | They set `targeted` |
| `answer.body` of `http` | `answer.text` or `answer.bytes`. Answers over 100 MB need `max_size` |
| Any header in `http` | `Host`, `Content-Length` and the like are refused, and so are doubled ones, and a body with `.get` and `.head` |
| `files.list` | `files.entries`. Chosen and dropped files come as a `File` without their data |
| Every name of the library is known | 59 names are, and all others are imported. `mosaic fix` writes the imports |
| `mosaic search` was another name for `mosaic docs` | It looks for packages |
| `max_width: 100%`, `min_width: .hug` did nothing | They work, so a few layouts change |
| `notifications.ask()` asked for the permission | `notifications.request()` does, and `ask(…)` shows a message with buttons (`local/answers`, being built) |
| A `match` over `DropItem` had two cases | It needs `case picture(data)`, too (`local/paste-pictures`) |
| `location`, `microphone` and `camera` in `[publish.permissions]` of `mosaic.toml` | `location_reason` and so on in the `app` (`local/location`, being built) |
| A program's own `files` service had `move(from, to)` | Its `move` needs `overwrite: bool = false` too |
| An address with any scheme led to its place, if a package had registered it by hand | Only those in the setting `schemes` do |
| `mosaic render`, `tree` and `try` showed a program for terminals in a window | They show it in cells, so its pictures change (`local/newcomer-4`) |
| A program could always be started twice | On Linux and Windows, one with `schemes` is there once. `once = false` gives back what was before |

## Branches

- **Kept runs with some code of their own:** `lib4-trial-whole`, `pages-probe-whole`, `pages-probe2-whole`.
- **Earlier states whose content is in later branches:** `library-2-{asset,choose,core,fits,grid,platform,ui}`, `pages-code`, `pages-markdown`, `lib4-trial`.
- **Only a report or a merge is left in them:** `library-4-joined`, `nvidia-dashes`, `nvidia-pictures`, `repairs`, `layout`, `threads`, `look-syntax-2-joined`, `operators`.
- **Experiments that can probably go:** `attack-5-6-fixes-try`, `attack-5-6-fixes-2-try`, `attack-fix-syntax-try`, `attack-fix-syntax-2-try`, `attack-fix-proofs-try`, `race-threads-try`.
- **I would keep:** `cards`, `command-line`, `prover-library`, `space`, `space-3d`, `space-size`, `live-2`, all that begin with `race`, `whole` and `join` (the same commit), `agents-2-saved`, `attack-2-3-check-rest`, `nvidia-rounds`.
