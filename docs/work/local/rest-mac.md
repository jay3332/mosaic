# What else fails on the Mac
Status: ready
Updated: 2026-12-25 00:23 UTC
Paths: the report; `crates/mosaic_tui` where it is about macOS

## Done

### `mosaic_tui`: what the failing tests were about

**Only the tests were wrong** in what the board names:

- **-1 instead of 0 at `ends.rs` line 47.** The tests start the program as the first one of a session with a terminal of its own. When such a program ends, macOS takes the terminal away from everybody who has it open (`revoke`), so `tcgetattr` fails with `ENOTTY` at the end where the program was. Linux doesn't. The program had already put everything back by then, and what it wrote last arrives. The tests now ask at the other end, that of the emulator, which works on both systems. I checked that they still notice it: with `tcsetattr` taken out of `restore`, 9 of 13 fail.
- **`unknown mode 1034`.** That is `/bin/bash` of macOS, version 3.2, which turns it on for its own line. No program of ours sends it. The emulator knows it now, and the test doesn't count it.
- **`signals` hung now and then**, in 8 of 15 runs: whoever starts the tests in the background of a script passes on that Ctrl+C is ignored, and the crate leaves that alone on purpose, as for `nohup`. The tests now start programs with the usual handling. 12 of 12 runs in the background pass since then.
- `rests` compared two empty texts on macOS, because it read `/proc`. It counts how often the threads of the program ran now, and there is no difference in two seconds: a program where nothing moves isn't woken.
- `mouse_and_clipboard` would have written to **the clipboard of whoever runs the tests**, since `pbcopy` is found even without a `PATH`. It gets programs of its own in the place of `pbcopy` and `pbpaste`.

### `mosaic_tui`: what was wrong in programs

These came up behind the ones above, or in tmux. Each has a test now. I took out 1 to 7 one by one and saw a test fail each time; 8 has tests of its own for each version, without that trial.

1. **A crash that was sent left the program running with a terminal that was already put back** (`crash` in `sys/unix.rs`), on macOS. The code asked `si_code` whether somebody only sent the signal, but macOS says the same for both: `SIGSEGV` with code 2 and address 0. Real crashes did end.
2. **Nobody learned that the stack was full.** After a real crash the handler of the standard library got a second signal, without the address by which it knows. The program ended with `SIGSEGV` and no word. It is called with the first one now and says "thread 'main' has overflowed its stack". By reading, Linux had the same mistake. What is lost: a report of macOS about a crash no longer names the address, only the place in the program.
3. **Copied letters outside of ASCII were wrong without a locale.** `pbcopy` then takes text for Mac Roman: "zwölf" became "zw√∂lf". I saw it on a pasteboard that nobody uses, not on the clipboard. Both programs get `LC_ALL` now.
4. **A program that was stopped with `SIGSTOP` hung after `fg`**, in about half of the cases, in zsh, bash 3.2 and bash 5. While it was stopped, `select` had seen the letters that were typed for the shell, and the program then waited to read them, in a terminal that was still the shell's. Signals come first now, and the keys are looked for again. 24 of 24 times it goes on, in four shells. It also put its title onto the terminal's pile twice, so that the title stayed after the end.
5. **Option didn't move by words.** Ctrl with an arrow changes the desktop on a Mac, so there was no way to do it at all. Alt with Left, Right, Backspace and Delete, and `ESC b`, `ESC f`, `ESC d`, now count as the same with Control if the program had no use for them. This is so on every system, since a Mac may be at the other end of SSH.
6. **Command with Left selects everything in Ghostty**, and what is typed next replaces it, as far as can be told without its window: it sends Ctrl+A for it, Ctrl+E for Right and Ctrl+U for Backspace. Where keys come in the protocol of Kitty, a real Ctrl+A looks different, so these three are now the start and the end of the line, and deleting to its start.
7. **Light letters on white in the terminal of macOS.** The crate asks this terminal nothing, because it shows some questions as text, and so took it for dark. It does tell its colors, as its program file says, so it is asked for these and nothing else.
8. **Fewer colors than there are in the terminal of macOS 26**: it has all of them since this version and says so in `COLORTERM`, which was ignored. Older versions still get 256.

5 and 6 come from Ghostty's own list (`ghostty +list-keybinds --default`, 1.4.0) and from `keyMappings.plist` in the terminal of macOS (version 466); 7 and 8 from the texts in its program file. **No window of these terminals was opened**, so somebody has to look: see below.

Clippy 1.98 had one complaint in `screen/mod.rs`, in a commit of its own.

### `mosaic_c`: only the report

I made both corrections here for a trial and took them out again. With them, all tests of the crate pass on this Mac but the one of point 3.

1. **`kernels_of_the_examples`.** `List<Weight>` and `List<int>` are two types in C, `List_Weight` and `List_int`. The caller has a `List_Weight`. `list_of` in `src/code/kernel.rs`, line 311, looks for the type of the parameter by what the items are at the bottom, and takes the first that fits: `List_int`. Clang 23 from LLVM refuses that, Apple's Clang 21 only warns, and I suppose so do the compilers in the container. Correction: first look for a list of exactly this type, and only then for one with the same type at the bottom.

   ```rust
   fn list_of(&self, item: TyId) -> TyId {
       let find = |is_it: &dyn Fn(TyId) -> bool| {
           let mut ids = self.program.types.iter().map(|(id, _)| id);
           ids.find(|id| matches!(self.layouts.get(*id).repr, Repr::List(of) if is_it(of)))
       };
       let base = self.layouts.base(item);
       find(&|of| of == item)
           .or_else(|| find(&|of| self.layouts.base(of) == base))
           .map_or(item, |id| self.layouts.base(id))
   }
   ```

   No program can run into it yet: `fade.over(a, b, by)` in a function of a program still ends with "specs, tests and unfinished code don't run in a compiled program" (`src/code/expr.rs`, line 103). It does get both types of lists, so it will as soon as that is finished.
2. **`only_what_changed_is_compiled_and_linked`.** `is_current` in `src/driver/cache.rs`, line 104, skips the first file that the compiler names, because that is the source, which is gone. Clang from LLVM names a file of the SDK first, `…/SDKs/MacOSX26.sdk/SDKSettings.json`, and the source second. So the source is looked for, isn't there, and the file counts as old. Apple's Clang doesn't do it. Programs are right, but for everybody with Clang from Homebrew, each build compiles all `extra` files and all C libraries again. Correction: leave out the source by its name.

   ```rust
   pub(super) fn is_current(object: &Path, needed: &Path, source: &str) -> bool {
       …
       files
           .split_whitespace()
           .map(|file| file.replace('\u{1}', " "))
           .filter(|file| file != source)
           .all(|file| time(Path::new(&file)).is_some_and(|t| t <= made))
   ```

   The call in `src/driver/mod.rs`, line 186, passes `unit.name`, and the test in the same file `"x.c"`. A line with `SDKSettings.json` in front of `x.c` belongs into that test, so that it fails on Linux too.
3. **`commands_are_asked_what_they_are`**, which the board doesn't name, fails on every Mac with Apple's processor: `src/driver/compiler.rs`, line 360, wants a `--target=` for `arm64-darwin`, but this is the Mac itself, which needs none. Only the test is wrong: it should take a target that isn't `Target::host()`.

## How it was tested

On the Mac of `machine.md`, while several others built and tested there (load between 16 and 128).

- `cargo test -p mosaic_tui`: 73 of 73 pass. `ends::*` 20 times in the foreground and 12 times in the background. Clippy with `-D warnings` for macOS, Linux and Windows, and `cargo fmt --check`: clean.
- **Not on Linux**: it was only checked with Clippy there. The new `crash` and `wait` need `cargo test -p mosaic_tui` in the container before they are merged.
- `MOSAIC_REAL=tmux MOSAIC_SEEDS=0..600`: tmux 3.7c shows the same as our emulator for all 600 random programs, in 68 s.
- **`tasks` and `ask` in tmux 3.7c**, on a server of its own, with the client in a pseudo-terminal whose keys, mouse and size came from a script:

| | |
| --- | --- |
| Colors | 24 bits, dark as the terminal says |
| Mouse | A click chooses and checks, the wheel scrolls the text to its end and back |
| Option | With Left (both ways of sending it), with Shift, with Backspace, and the letters `å∂é` |
| Size | 90 × 26, 120 × 40, 30 × 8 ("More room, please"), 60 × 20, and back |
| Ctrl+Z and `fg` | In zsh 5.9, bash 3.2 and 5, and fish: the shell has its terminal back, then the same picture is there again. In a text field Ctrl+Z undoes instead, as designed |
| The end | `q`, Ctrl+C, `SIGTERM`, `SIGHUP`, `SIGSEGV`, a panic, a full stack, `SIGSTOP` and `fg`, and `ask`: in zsh, bash 3.2 and fish, the modes of the system, the screen, the mouse, the cursor, the title and pasting are as before each time, and messages can be read. Nothing runs on when the window is closed |

What isn't tested: pictures (tmux has none here), a real mouse and keyboard, VoiceOver, input methods, older macOS, and a Mac with an Intel processor. After `kill -9` the terminal stays as it is, since nobody can do anything then; `reset` helps.

### All tests

Each crate by itself, `cargo test -p <crate> --no-fail-fast`, at most ten minutes each. All 28 with the shared branch as of the evening of 24 December. After I took in `50199bde`, 18 of them again; after `d8222c15`, `mosaic_tui`, `mosaic_shell`, `mosaic_gpu`, `mosaic_shader`, `mosaic_package`, `mosaic_js` and `mosaic_c` once more. The same ones fail each time, but for the last row.

| Fails | Known from | About macOS? |
| --- | --- | --- |
| `mosaic_c`: `kernels_of_the_examples`, `only_what_changed_is_compiled_and_linked` | the board | Clang of LLVM, see above |
| `mosaic_c`: `commands_are_asked_what_they_are` | **new** | Yes, only the test, see above |
| `mosaic_js`: **its own tests don't compile** | **new** | No: `src/css/motion.rs`, lines 405 and 412, call `script` and `keyframes` without their new argument, so none of the tests inside of the crate run anywhere |
| `mosaic_js`: `text` in `tests/library.rs` | **new** | Nothing in it is about macOS: `if !(Short.from(short) == "abcde")` gets `type.optional`, while the interpreter's test with `expect` and the same comparison passes (`crates/mosaic_interp/tests/library/text.mos`, line 65) |
| `mosaic_prove`: `certain_steps_can_be_made`, `everything_that_programs_do_is_in_the_graph`, `problems_are_told_in_these_words` | the board, `mac-text.md` | The first and the last fail on Linux too, by `messages.md`. `everything_that_random_programs_do_is_in_the_graph`, the fourth of `mac-text.md`, passes now |
| `mosaic_check`: `one_file_is_like_all_files` | `messages.md` | No. `golden`, `calls` and `values`, which failed there, pass now |
| `mosaic_tools`: `every_template_is_right`; `mosaic_cli`: `new_packages_have_no_problems` | `messages.md` | No: `Router` isn't known in the template `site` |
| `mosaic_lsp`: `views_know_their_arguments` | `messages.md` | No |
| `mosaic_fuzz`: `both_forms_of_a_program_do_the_same`, `programs_do_what_is_known_about_them`, `the_parser_agrees_with_the_grammar` | `messages.md` | No, by the names; I didn't compare the reasons |
| `mosaic_shell`: `pictures_are_the_right_way_up_and_waiting_costs_nothing`, **now and then** | `frames-144.md` | 4 of 6 runs failed, while others built (load around 100): 12 to 24 ms of work in 4 seconds where 5 are allowed, and up to 13 wake-ups where 8 are. Windows of other tests came in front of its own meanwhile, which is work. That this is the whole reason is a guess: it has to run alone on a quiet Mac |

What failed in `mosaic_rt` by `mac-text.md` passes now, also with `--features test-host`.

CI of this branch at `02f9cfd2` fails in *Editors* and in *Specification*, where this task changes nothing. The first fails in the shared branch at `d8222c15` too, the second passes there, and I have taken that in since. CI doesn't test `mosaic_tui`.

**Not run**, since they change something for whoever uses the computer: in `mosaic_shell` `the_clipboard_goes_both_ways` and `keys_accents_and_repetition` (the clipboard), `the_appearance_changes` (the whole desktop) and `displays_with_many_pixels`. Pictures of the screen were turned off, so the tests that compare them skipped that part; those that type and click need a right that this program doesn't have. **So eight tests of `tests/macos.rs` count as passed here and have tested nothing**: `an_input_method_composes`, `covered_windows_draw_nothing`, `files_are_chosen_in_dialogs`, `mouse_buttons_and_wheels`, `screen_readers_see_and_act`, `the_program_ends_from_its_menu`, `the_user_moves_and_resizes_the_window` and `windows_change_their_state`. The tests that are marked as ignored didn't run either: they need a browser or the network, or measure time.

## For a person

In a window of each terminal: Terminal, Ghostty, and iTerm2 and kitty if they are installed. `cargo run -p mosaic_tui --example tasks -- --crash`, and then:

1. **Terminal, with a light and a dark profile**: letters can be read, and the program is light in the light one. No stray letters appear when it starts. The green and blue are smooth, not of 256 colors; `echo $COLORTERM $TERM_PROGRAM_VERSION` says `truecolor` and 465 or more on macOS 26. If the light one is still dark, then `printf '\e]11;?\e\\'; cat -v` shows whether the terminal answers.
2. Type "one two three" into the field. Option with Left and Right goes by words, with Shift it selects, Option with Backspace deletes a word. Option with letters types `å∂`; Option with e and then e types `é`.
3. **Ghostty**: Command with Left and Right goes to the ends of the line, Command with Backspace deletes to its start, and nothing gets selected.
4. Select a word with a double click, Ctrl+C, and paste it into another program with Command and V, with `ö` or `牛乳` in it. Then the other way, with Command and V in the terminal.
5. Click, use the wheel and the trackpad, and select text while Option (Terminal: Fn) is held, which belongs to the terminal.
6. Make the window small and large while it runs, and move it to a display with another scale.
7. Ctrl+Z with the list focused (Tab), look at the shell, `fg`. Then `kill -STOP` from another window, and `fg`.
8. End with `q`, Ctrl+C, F12 (panic), F11 (full stack), and by closing the window. After that: typing shows letters, moving the mouse writes nothing, the title and the cursor are as before.
9. A program with a picture in Ghostty, iTerm2 and kitty, also while it scrolls. `tasks` has none.
10. Japanese with the input method of macOS in the field: what is being typed stands at the caret.

## Questions

None that block.

## For others

- `mosaic_c`: the three points above.
- `mosaic_js`: the two rows of the table. The first hides whatever else fails inside of the crate.
- `mosaic_shell`: the last row of the table.
- `mosaic_shell`, `tests/macos.rs`: `the_clipboard_goes_both_ways` and `keys_accents_and_repetition` write to the general clipboard of whoever runs the tests, and the first only brings text back, no pictures or files. `the_appearance_changes` turns the whole desktop dark or light for a second. These would better be asked for, as `displays_with_many_pixels` could be.
- `README.md` of `mosaic_tui` has the new line for tmux on macOS and the one about Option.
