# Puzzles

Four logic games from Simon Tatham's Portable Puzzle Collection, and the frame that they share: Net, Pattern, Tents and Untangle. Every puzzle is made on the spot by a generator, and a solver has checked that it can be solved by thinking alone.

## Where it comes from

- Original: [Simon Tatham's Portable Puzzle Collection](https://www.chiark.greenend.org.uk/~sgtatham/puzzles/), from its [repository](https://git.tartarus.org/?p=simon/puzzles.git), commit `a7c7826` of 30 July 2025, written in C.
- This software is copyright (c) 2004-2024 Simon Tatham. Portions copyright Richard Boulton, James Harvey, Mike Pinna, Jonas Kölker, Dariusz Olszewski, Michael Schierl, Lambros Lambrou, Bernd Schmidt, Steffen Bauer, Lennard Sprong, Rogier Goossens, Michael Quevillon, Asher Gordon, Didi Kohen and Ben Harris.
- License: MIT, see [`LICENSE`](LICENSE).

## Lines

| | C | Mosaic without tests | Tests |
| --- | --: | --: | --: |
| The frame: `midend.c`, `puzzles.h`, `random.c`, `misc.c` → `frame/` | 3,379 | 1,070 | 539 |
| Net: `net.c`, `findloop.c`, `dsf.c` → `net/` | 2,514 | 986 | 256 |
| Pattern: `pattern.c` → `pattern/` | 1,723 | 592 | 202 |
| Tents: `tents.c`, `matching.c` → `tents/` | 1,926 | 896 | 250 |
| Untangle: `untangle.c` → `untangle/` | 1,446 | 526 | 243 |
| Pages, dialogs, theme and the four small pictures: `src/*.mos` | | 736 | 65 |
| **Together** | **10,988** | **4,806** | **1,555** |

Counted the same way on both sides: no blank lines and no comments. In characters without indentation, it is 265,554 to 142,648. The numbers don't compare the languages alone. In the C files, about 490 lines are for an editor, for solvers as programs of their own and for finding mistakes. More is for printing, and `misc.c` also serves the other games. None of that is here. On the other side, the original has its windows, menus and dialogs in a frontend for each system, and those aren't counted.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `struct game` in `puzzles.h`, a table of 42 functions and some flags | the traits `Puzzle<P, U>` and `Params` in `frame/puzzle.mos` | Two traits, because parameters are a type with functions of its own. 10 of the 30 functions have a default, because not every game needs them. |
| `game_params`, `game_state`, `game_ui` | `NetParams`, `Net`, `NetHand`, and the same three for each game | The same three parts. The position is what undo brings back. The hand is what the player holds, and undo leaves it alone. |
| `free_params`, `dup_params`, `dup_game`, `free_game`, `free_ui`, reference counts | nothing | They are values. A move is `var next = self`, a change and `return next`. |
| `game_drawstate`, `redraw`, `draw_update`, `blitter` | `func picture(scene) -> View`, and a `draw` for each game | The original remembers what stands on the screen and paints only the rest. Here the runtime knows what has changed. |
| `midend` with `states`, `statepos`, `oldstate`, `anim_time` | the generic struct `Midend<P, S, U>` in `frame/midend.mos` | It is a value without a clock and without a window. A test presses keys and lets time pass by calling `tick(100ms)`. |
| `newgame_undo`: the old game as a text in memory, and a check while it is read | `earlier: List<Midend<P, S, U>>` | Keeping the old game is one assignment. |
| `interpret_move`, which gives a move as text, or one of `MOVE_UI_UPDATE`, `MOVE_NO_EFFECT`, `MOVE_UNUSED` | `press(hand, input) -> (U, Reply)` | The special pointers are the cases of an enum. The changed hand is given back, because the function doesn't change its arguments. |
| `int button` with `LEFT_DRAG`, `CURSOR_UP`, `MOD_SHFT` and so on | `enum Input` | Each case has what belongs to it: `press(button, spot)`, `arrow(way, shift:, control:)`. |
| `execute_move` | `after(move) -> Self?` | The same: moves are texts, so they can be saved and played again. `none` for a text that is no move. |
| `config_item`, `configure`, `custom_params`, `get_prefs`, `set_prefs` | `Setting` in `frame/settings.mos`, `SettingsDialog` in `forms.mos` | The same idea. One dialog shows any list of settings. |
| `midend_serialise`, `midend_deserialise` | `save_text` and `game_from` in `frame/saving.mos` | The same file format. The 19 messages are an enum, so a test can ask for one. |
| `random.c` | `frame/random.mos` | The same numbers. Words with a sign and `wrapping_add` take the place of `uint32`. |
| `midend_game_id_int` with pointers into the text | `mutating func open(id:, fresh:, alone:) -> string?` | The new game is put into `self` as a whole at the end, so a mistake can't leave half of it. |
| `midend_process_key`, the frontends' code for the mouse | `Midend.press`, `frame/pointing.mos`, `frame/keys.mos` | Buttons in the wrong order are put right in one place, as in the original. What a finger means is new. |
| `#ifdef STYLUS_BASED`, `#ifdef USE_DRAGGING` | `spot.finger` | The original decides when it is built. A tablet can have a finger and a mouse at once, so it is decided at each press. |
| `do_recurse` in `pattern.c` | `concluded` in `pattern/lines.mos` | The original tries all ways to lay the runs and cuts off what it has seen. This goes over the line twice. It draws the same conclusions. |
| `solve_game` of Tents and Net, with buffers that the caller makes | `solved(…) -> (Verdict, …)` in `tents/solver.mos` and `net/solver.mos` | The verdict was -1, 0 and 1 in one game and 0, 1 and 2 in another. |
| `matching.c`, `findloop.c`, `dsf.c` | `tents/matching.mos`, `Loops` and `Groups` in `frame/groups.mos` | Only what the four games need. |
| `dotprod64`, `cross` in `untangle.c` | `crossing` in `untangle/graph.mos` | `int64` instead of two halves. Numbers stay below 30,000, so nothing can overflow. |
| `const game *gamelist[]` and a program for each game | a card in `shelf.mos` and a route in `main.mos` for each game | A trait is no type, so there is no list of games. |

## What was left out, and what is different

**The numbers are the same.** `random.c` was translated bit by bit, and the generators ask for random numbers in the same order. So a random seed such as `15x15dt#12345` makes the same puzzle as in the original, and game IDs and saved games go both ways. The small pictures on the first page are the saved games from which the original makes its icons (`icons/*.sav`).

**Left out**

- The other games of the collection.
- Printing, and all functions for it: `print`, `print_size`, `midend_print_puzzle`, `printing.c`, the patterns for printed colors.
- The frontends, and what only they use: `identify_game`, the sizes of windows, `request_keys` and `current_key_label` for buttons on the screen, `midend_get_cursor_location`, `midend_freeze_timer`. The frontends' help texts are not copied: the texts in *How to play* are new.
- The command line, and with it making many puzzles at once.
- The environment variables that change the first settings, the presets, the colors and the size of the tiles, such as `NET_PRESETS`, and `PUZZLES_SHOW_CURSOR`.
- What none of the four games uses: menus with more than one level, a clock for games against time (`TIME` in a file is read over), puzzles whose description changes with the first move (`PRIVDESC` too), buttons that win over others (`BUTTON_BEATS`), the flag for keys on the number pad.
- The editor for graphs in `untangle.c`, the programs `patternsolver`, `tentssolver` and `patternpicture`, and the output for finding mistakes.
- `Ctrl+N`, `Ctrl+R`, `Ctrl+Q` and `Ctrl+_`. Browsers and systems have their own use for them. The letters without Ctrl work, and so do `Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y` and `Ctrl+S`, which solves.

**Different on purpose**

- *Large puzzles.* The original makes any size, however long it takes, and stops only where its numbers end. Here a puzzle is made while the window stands still, so there is a limit: 400 squares for Tents, 1,600 for Pattern, 2,500 tiles for Net and 100 points for Untangle. At the limit it took 3 to 11 seconds, with one seed for each game. A puzzle that comes with its description, by an ID or a file, can be larger: 10,000 squares or points, and 100,000 tiles in Net.
- *Fingers.* One tap goes through the values of a square, as in the original's version for a stylus, and dragging paints. In Net, a finger can also turn a tile by dragging it round, which comes from that version too. A finger that rests for half a second is the second button. Where a mouse has to be within 12 pixels of a point in Untangle, a finger has 26.
- *The middle button* is also Shift and click.
- *How a game ends.* A badge says "Solved" or "Auto-solved" for all four games. The original has a line of text only in Net, with "COMPLETED!" and "Auto-solved.", and a flash in all of them. The flash is here too.
- *Undo* is a button that can't be pressed when there is nothing to undo. The original also offers it when only a game of another size came before, and then nothing happens. When a game was opened by its ID, redo can't bring back one from before. In the original it can, if undo went over a new game before that.
- *Games stay.* The game and the preferences of each kind are kept after every move, and are there after a restart. The first page shows them.
- *IDs.* Spaces before and after a typed ID don't count.
- *Net.* A game ID without the letter `w` is a field that ends at its sides. In the original it goes on at the other side if the game before did. `J` mixes the tiles with numbers that come from the seed of the game, so the same game mixes the same way. The original takes new ones each time. The cursor also shows when Enter does nothing on a locked tile. The status is empty when the source has no wire and when everything is connected.
- *Tents* has a line that counts tents and trees. The original has none.
- *Untangle.* Tab goes on to the buttons after the last point, and Shift and Tab before the first. In the original, it goes round for ever, and nobody would get out of the picture with the keys. Space goes round here as well. A click takes the point that is really nearest. The original compares whole tiles, so of two points close together it can take the other one. Places in a file with numbers above 30,000 are refused, and with more than 429 points the grid of the preference "Snap points to a grid" is coarser.
- *Sizes of tiles* are whole numbers of pixels that fit the window, at most 112. The original starts with a size for each game and lets the player change the window. On a phone, the numbers of a 30x30 Pattern are hard to read.
- *Files* have to be UTF-8. In old files, a seed can stand there with any bytes, and then the file can't be opened here.
- *A wrong solution in a file* is told when somebody asks for it. In the original, a text that is no move ends the program, and a solution of another puzzle is shown all the same.
- *Colors, letters and pictures* are new, with a light and a dark form. In Pattern, black stays dark and white stays bright in both.

**What to know when using it**

- A screen reader hears the name of the game, its size, the status and whether it is solved. It doesn't hear the squares. The original has nothing for this either, but a grid of single squares would be better.
- The menus are as wide as the window. The library makes them so at the moment, not this program.
- In the dialog for game IDs, the text field doesn't have the focus at the start, although the program asks for it.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

125 tests ran, and all of them passed. They run without a window:

- The frame has 20 of its own with a game that only counts to three, and 25 more for random numbers, files, keys, fingers and other parts.
- Net makes the networks that the comments of `net.c` name for three seeds, one of them with 1,200 tiles.
- For every preset of the four games, puzzles are made from several seeds. A solver that isn't told the solution finds the same one without guessing. For Untangle, which has no solver, the known solution has no crossing lines. The tests do this for 137 puzzles. Once, outside of this folder, it was done for 1,125 others: 420 of Net, 300 of Untangle, 240 of Tents and 165 of Pattern.
- Hard puzzles in Tents can't be solved with the easy rules.
- The four saved games of the original are opened and written again, and come out the same to the last byte.

6 tests **have not run**: those in `table_tests.mos`, which render pages. Mosaic can't run such tests yet. A tool has checked their types.

The original wasn't run. In its place, all four generators were written a second time in Python, by reading the C code, and compared with this port. That isn't in this folder. Both make the same puzzles for 27 seeds in Tents, 30 in Pattern, 108 in Untangle with 4 to 40 points, and 86 in Net with 15 sizes, some of them with barriers or with more than one solution. This found a mistake: points that are equally far were tried in another order, and 44 of the 108 seeds in Untangle gave another puzzle. The new way to solve a line in Pattern was compared with `do_recurse`, written in Python as well, for 120,000 random lines, and for 3,000 of them with trying all possibilities.

The program was painted and used with a small tool around Mosaic's own engine, until `mosaic run` and `mosaic render` are there. All five pages were seen in windows of 1280 and 390 pixels, light and dark, in low windows such as 844x390, and with sizes up to 30x30 and 25 points. These were tried with the mouse and with the keys: turning and locking, painting and dragging, solving, undo and redo, also over a new game, the menus, the dialogs with right and wrong input, opening files, also a wrong one and one of another game, and a window that changes its size. The steps of the six tests were done by hand this way and gave what the tests expect. Fingers were tried only in tests of the logic.

**Speed.** In the interpreter, on average over 20 seeds: 0.03 s for a Pattern of 15x15 and 1.1 s for one of 30x30, 0.3 s for a Tents of 15x15, 0.08 s for the largest Net of the menu and 0.05 s for the largest Untangle.

## Worth reading

- [`src/frame/puzzle.mos`](src/frame/puzzle.mos): what a frame can ask of a game. A trait function gives a `View`, so [`src/table.mos`](src/table.mos) is one page for all games and knows nothing of their pictures.
- `new_game` and `undo` in [`src/frame/midend.mos`](src/frame/midend.mos): the whole game is a value, so undo over "new game" is an assignment.
- [`src/frame/pointing.mos`](src/frame/pointing.mos): mouse, pen and finger as a struct that turns what happens into inputs. It has no view, and five tests.
