# From the ninth machine: what needs a decision, and what changes for programs

Status: working
Updated: 2026-12-30 08:51 UTC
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

On 30 December, 58 old branches were deleted: 27 that were named here (runs that nobody joins, saved states of work that was finished later, reports), and 31 of the ninth machine that are completely contained in `local/both`. Their last commits are kept in the clone of the ninth machine.

**Still there although they are old:** `cards`, `command-line`, `prover-library`, `space`, `space-3d`, `space-size`, `live-2`, all that begin with `race`, `whole` and `join` (the same commit), `agents-2-saved`, `attack-2-3-check-rest`, `nvidia-rounds`, and those of the eighth machine.

## New: what the eighth machine wanted to ask

It has stopped, and these were still open. Without an answer the recommendation counts, and each can be changed later.

| | Question | Recommendation |
| --- | --- | --- |
| A | Phones: should text follow the size that the person has set in the system, without a setting in the `app`? Today it needs `text_scale = system.text_scale`. | Yes, with a way to turn it off. Apple and Google expect it, and so does WCAG 1.4.4 |
| B | Phones: `Select` as a sheet from the bottom, and a swipe from the edge to go back? | Yes to both |
| C | Phones: buttons that look like those of the system? | No. A program looks the same everywhere, as its theme says |
| D | Recordings of the microphone are WAV with 24 kHz. Is that right? | Yes for speech, and it is small. Another quality can be a setting later |
| E | A program with `impl gpu` takes 100 MB more memory once the graphics card is open. | Accept it, because only such programs pay |
| F | `--quick` builds without a C compiler take 6.5 MB more in the command. Should a linker come with it, too? | The 6.5 MB yes. The linker later, when somebody without developer tools wants to build natively |
| G | A program without `targets` that shows a 3D scene fails in `mosaic build`, because it is built for the web, too. | Leave out such a target with a note, and fail only if nothing is left |
| H | The exit code after a panic: 1 or 70? | 70, so that scripts can tell a mistake in the program from an error that it reports |

Somebody has to listen to the sounds once on each real system, and to look at the menu bar on a Mac.

## To look at: how menus and settings are written

Asked for by you, built, and in `local/six-together`. A `Command` says once what something is called, which keys it has and what it does. Buttons, menus and the palette show it:

```mosaic
component Main {
  state notes: List<Note> = []
  state is_choosing = false
  let create = Command("New note", keys: Shortcut("n"), run: () => notes.push(Note()))
  let choose = Command("Settings…", keys: Shortcut(","), run: () => is_choosing = true)

  MenuBar(menus: [BarMenu("File", [create])], settings: choose)
  NoteList(notes)
  SettingsDialog(bind open: is_choosing)
}
```

On a Mac the menus stand in the bar of the system, and *Settings…* in the program's own menu. On Windows, Linux and pages they are a row in the window. *Undo*, *Copy* and the others of *Edit* are there without a word. A window of its own for the settings is in work. The reasons are in `docs/design/menus.md`.

If you would write it in another way, say so before the first release, because it is hard to change later. And please look at it once on a real Mac.

## New on 30 December: packages from your own server, text sizes, and SQLite

The recommendation counts until you say something else. Details: `docs/work/local/package-files.md` and `phone-habits.md`.

| | Question | Recommendation |
| --- | --- | --- |
| I | Where does the job run that checks new versions of packages and writes the files for them? | A workflow in `mosaic-packages`, once a day and after each merge, without secrets in the part that visits the repositories of strangers |
| J | Where are the files until there is a domain? | GitHub's pages of that repository |
| K | When does the domain have to be there? | Before the first release that uses the files by default, because its address stands in every `mosaic` that is given out |
| L | Who makes the keys that sign the list? | You, both of them, and the second one never on a computer with a network |
| M | On phones with very large text, titles grow less than text (20 becomes 34, not 40), so that long words don't break. WCAG 1.4.4 asks for twice the size | Keep it, as Android does, and say so in the guide |
| N | The database package brings SQLite along: two files with 10.5 MB, 2.5 MB compressed. Once they are in `main`, they stay in its history for good. Where do they go? | Into a repository of its own for the package, such as `mosaic-database`, which you would create. This one keeps the package's own code and fetches SQLite with a fixed checksum for tests. It isn't merged with the files before you answer |
