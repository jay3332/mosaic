# Links to what somebody wrote in the playground

Status: ready
Updated: 2026-12-30 17:53 UTC
Paths: `crates/mosaic_tools/src/{share.rs,lib.rs}`, `crates/mosaic_cli/src/commands.rs`, `crates/mosaic_cli/src/commands/about.rs`, `crates/mosaic_cli/tests/program/{check,find,usage}.rs`, `playground/README.md`, `playground/test/{address,module}.test.mjs`, `docs/design/{reach,tools}.md`, `docs/guide/01-first-program.md`

## Done

- **The page had all of it already**, since `local/playground`: *Copy link* puts the program after the `#`, packed with `CompressionStream` and with a version in front, `#1.…`. A link that is cut off, changed, too long or too new gets a sentence that says so. The program of the visitor stays. Only a test with 100 kB was missing.
- **`mosaic share a.mos` prints the same link**, and `--json` gives `{ "link": … }`. Nothing is sent. It has the limits of the page: 64,000 characters packed, 300,000 unpacked.
- The playground has one file, so a link has one, too. `mosaic share` prints no link for a folder, for a file that imports others, whose first one it names, and for a program that is longer than what the page takes.
- The guide has no examples that open in the playground, so there was nothing to change.

## How long the links are

Made by the page. Those of the command are about 1 % longer or shorter at most, because they are packed by another library.

| Program | Lines | Bytes | Link, in characters |
| --- | --- | --- | --- |
| `component Hello { Text("Hello, world") }` | 1 | 41 | 101 |
| `examples/counter.mos` | 33 | 881 | 643 |
| `examples/todo.mos` | 163 | 4,453 | 2,265 |
| The first 300 lines of `examples/darkroom.mos` | 300 | 10,458 | 5,009 |

41 of the characters are the address of the page and the version. From 4,000 on, the page says that some apps cut off long links.

## What a program out of a link can reach

Read in the code, from the interpreter to the page. There is no frame: the program isn't JavaScript, but data for an interpreter in WebAssembly, on a thread of its own.

| | |
| --- | --- |
| The page, its address and its history | No. The module gets three functions, which measure and paint emoji. A new test looks that there are no others |
| `localStorage`, cookies, what the visitor has written | No. `storage` of a program is a list in the memory of the module, and is gone with it |
| Network | No. Every request is answered with "offline", sockets too, and pictures of addresses aren't loaded |
| Files, place, camera, notifications, secrets, functions in JavaScript | No. Each is refused |
| Windows | Only with a press outside of the program: an address that it wants to open is a button in the console, with the whole address on it. Only `http` and `https`, without a password in it, and the new page can't reach this one |
| Clipboard | It can write a text there within a second after a press or a key in the program. It can't read it. It gets the text only if somebody pastes in it |
| Time and memory | After 4 s without an answer it is ended, and with more than 512 MB, too |
| What it knows | What is typed in it, the language, the time zone, the size of its window, dark or light, and whether motion is reduced |

So **a program can't send anything by itself**. What it knows could only leave with an address on that button, if somebody presses it.

**It waits for *Run***, also after a change and another visit. That is on purpose and was decided on the board: it could look like a page that asks for a password, on an address that people trust. The code is visible beside it meanwhile.

## How it was tested

- Tool 52786662785 built the command from eea3a0395, the newest commit with code. It runs no tests.
- Try 52804041128 on `local/site-packages`, which has this branch in it: all tests of `mosaic_tools` and `mosaic_cli` pass, among them the new ones in `share.rs` and `find.rs`.
- By hand, with that command: a file that imports others, one that is too long, a folder and a missing file each get their error and their exit code.
- By hand, with the command of that run and `unpack` of the page in Node: the links of all 16 examples, an empty file, one with emoji, `é`, `ß` and Japanese, one with 100,000 characters and one with 300 lines give the same program again. Only the ends of lines from Windows become plain ones. A link that is cut off, and one with version 7, get their sentences.
- `node --test playground/test/address.test.mjs`: 6 tests pass, among them the new one with 100 kB and letters outside of ASCII.
- **Not run yet**: the page in a browser, and the new test in `module.test.mjs`, which needs `show.wasm`. Both are for the next run of Site.

## Questions

None. A program out of a link waits for *Run*: that was asked again and stays.

## For others

- `mosaic share` and the page have the address and the two limits twice, in `share.rs` and `address.js`. When the site gets a domain, `share.rs` needs the new address.
- If a mistake in the syntax hides an import from the checker, `mosaic share` still prints the link, and the page shows the mistakes.
