# Works in the background on real threads
Status: ready
Updated: 2026-12-28 12:18 UTC
Paths: crates/mosaic_c, crates/mosaic_rt/src/{foreign,stop}.rs, crates/mosaic_fuzz/src/{print/case,compare/native}.rs, crates/mosaic_js/src/explain.rs

By the eighth machine, on top of `local/threads`. It contains `local/background-3`, which was finished and never joined (`in_background` in web and native programs, in place). **Taken from the list:** step 9 of [low-level.md 10](../../design/low-level.md#10-order-of-building), for native programs.

## Done

- **A work runs on a thread of its own**, if only data and handles of C go in and come out (no functions, views, tasks, images) and it reaches nothing that belongs to the window. The generator decides this for each work (`mosaic_c/src/background.rs`). All others run in place as before, with the same result.
- **Works that call C** run on threads too, each with a line for the handles that it makes, and with the lines of those that it gets. So a handle belongs to one work at a time, and a call from the window waits, as for `async` functions of C. In place stay: functions of Rust and JavaScript, calls that give C a function, and handles inside of lists that go in.
- **What goes in is marked** by a function for each type (`T_mark`), one block after the other, so deep values need no stack. The result needs no marks and isn't copied.
- **As many at once as there are processors but one**, at least 2 and at most 64, in the order of their calls, with a stack of 8 MB and behind the window (`nice` 5 on Linux and Android).
- **`print` and stops** come in the turn in which the value arrives, with the code, message and line of the work. A work that is cancelled before it begins never begins.
- **Tests run in place**, so that they are the same each time. So do programs in a page, libraries, and programs from the compiler of Visual C++.
- **Found on the way:** a finished native program with `in_background` and without tests didn't compile on `local/background-3`, because only tests included `work.h`. And 6 of 150 random programs were reported as wrong because their own text began with the sign that the comparison uses for itself.
- **Found on the way, too:** a variable that had given its value away and got a new one in a `defer` never freed that one (natively). And `mosaic-fuzz shrink` ended without a word in the build that its README names, because finished builds abort at a panic: it has a profile of its own now, `--profile fuzz`.

## Measured

Finished program (`speed`, Clang), Linux:

| | In the turn | As works |
| --- | --- | --- |
| Four computations of 0.8 s | 3,200 ms | 820 ms |
| 1.2 million texts made from 1.2 million rows | 59 ms | 33 ms |

The way in for 1.2 million rows (3.6 million blocks) takes 29 ms of the window's time, and nothing the second time. A work that does nothing takes 0.3 ms from its call to its value.

## How it was tested

- `tests/tasks.rs`, `works_on_threads`: 11 cases in `tests/threads.mos` that share, change, drop and give back values while the window goes on, compared with the interpreter, also cancelled at once, with every block counted. 20 rounds with Clang and GCC at several levels. On GitHub also with the sanitizers for addresses and for races.
- `tests/later.rs`, `works_call_functions_in_c`: four works with one handle of a library that loses numbers when two use it at once, handles in structs, made and closed in works, two that belong together (the window waits before it closes one while a work has the other), also cancelled.
- `tests/whole.rs`, `works_run_beside_the_window`: a program with the real library.
- Random programs, each as a whole in a work: the new part `c-apart` of `mosaic-fuzz`. 1,165 of them ran that way, and 1,984 others as they are with GCC. (Three quarters of the programs that it makes use services with state, which this part leaves out: its last lines say how many really ran.) They found the next one.
- **A block that was freed twice**, in optimized programs since long before this branch: the last use of a list in a guard or a condition behind another test, as in `case "a" | _ if all.fold(…) => …`. When that test failed, what came next freed the list again. `tests/std.rs`, `values_that_a_later_test_uses_up`, fails without the repair.
- `runtime/tests/threads.c` under the sanitizer for races finds none in the core (GitHub, run 52266000902). One program there only needed an option, because it asks for more memory than there is on purpose.
- On GitHub: *Whole* (run 52283727638), in which only the two tests fail that fail without this branch, too, and the native tests on x86-64 and on ARM with all sanitizers (runs 52290230481 and 52290234155).

## To do

- Leaving a work that runs and that nobody waits for: today it goes on to its end and its result is thrown away. When it stops after it was cancelled, what it had made isn't freed.
- Works with functions of Rust, functions for C, and images; pieces of `map`, `filter` and `sorted`; workers on the web.
- The window gives a very large value back in one go, not in pieces.
- When the program ends, it doesn't wait for works that run.
- A mistake of the generator of random programs: `yarrow<int?>(-28).map(…)` gives a type that doesn't fit its value (seed 910112 of `pure`, size 25).

`local/joined` has this branch joined with the ninth machine's `local/both`, where `foreign.c` was in conflict. Whoever joins should take that.
