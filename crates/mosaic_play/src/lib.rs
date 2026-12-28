//! Mosaic in the browser: checker, fixes, formatter, outline and the generator for the web, as one WebAssembly module.
//!
//! A [`Play`] has the files of one program. It is asked in JSON and answers in JSON, with [`Play::ask`]:
//!
//! ```
//! let mut play = mosaic_play::Play::new();
//! let answer = play.ask(r#"{"do": "check", "files": [{"path": "main.mos", "text": "const a = b\n"}]}"#);
//! assert!(answer.contains(r#""code":"name.unknown""#));
//! ```
//!
//! The functions below it, such as [`Play::check`], do the same for Rust.
//!
//! # Requests
//!
//! A request is an object. `do` says what is wanted. Any request can have `files`, which are then set before anything else:
//! all files of the program, each with `path` (below the source root, such as `main.mos` or `cards/row.mos`) and `text`.
//! They stay until others come, and files whose text is the same aren't parsed again. So whoever asks can always send them,
//! and never has to know what the module has.
//!
//! Who knows it can send less: with `gone`, a list of paths, `files` are only those that are new or different, and all others stay.
//! `packages` is what the request `mosaic/preview` of the language server says about packages, for programs that need some: a list with the one that
//! is opened first, each with `name`, `folder` (what the paths of its files begin with), `version`, `language`, `uses` (the names that it imports
//! others with, and their folders) and `assets`. It has to come with all files when it is there for the first time.
//!
//! | `do` | Also takes | Gives, besides `ok` |
//! |---|---|---|
//! | `version` | | `version`, `interface` (a number that grows with changes that old pages wouldn't understand), `web` (whether `compile` can work), `show` (whether programs can run), `requests` (every `do` there is) |
//! | `files` | | Nothing. It only sets `files` |
//! | `check` | `limit`: how many problems are listed, 50 without it. `first`: the path of a file whose problems come first | `errors`, `warnings`, `fixable`, `diagnostics`, and `omitted` if there are more |
//! | `fix` | `likely`: also makes fixes that are guesses | `fixed`: what was done. `changed`. The rest as from `check`, about the new text |
//! | `apply` | `edits`: those of one fix | `changed` |
//! | `format` | `file`: only this one | `changed`. For files with syntax errors, which stay as they are, `errors`, `warnings` and `diagnostics` |
//! | `outline` | `file`: only this one | `name`, `files`, each with `declarations` |
//! | `explain` | `code`: `type.mismatch` | `code`, `severity`, `title`, `text`, `wrong`, `right` |
//! | `ask` | `message`: one of the language server protocol, see below | `said`: the messages that answer it |
//! | `compile` | `dev`: readable code. `run`: a function without parameters that the page calls. `component`: its name or its path, for one of them in place of the app. If nothing is said and the program has no `app`, it is the function `main`, or the component that `show` takes | `html`, `css`, `js`, `page`, `packages`, `run`, `sizes`, or why not: `diagnostics`, or `reason` and `missing` |
//! | `stop` | | Nothing, as it stops the module like a mistake in the compiler. That is how a page can try what it does then |
//!
//! `ok` says whether the program is all right, as in `mosaic check --json`. A request that can't be answered gives
//! `{"ok": false, "error": "…", "hints": ["…"]}`, and no other answer has `error`.
//!
//! **Problems** have the form of `docs/design/tools.md`. Next to `line` and `column`, which count characters from 1, every
//! place has `from` and `to`: UTF-16 units from the start of the text, for `text.slice(from, to)` and for editors. The
//! `start` and `end` of edits are in bytes, as everywhere else, and no use to JavaScript.
//!
//! **`changed`** lists files that are different now: `file`, the whole new `text`, and `changes`, the smallest pieces that
//! make it out of the old one, in order: `from`, `to`, `text`. The program in memory has the new texts, until `files` says
//! something else.
//!
//! # What editors ask
//!
//! With the feature `ask` it answers like `mosaic lsp`: `textDocument/hover`, `textDocument/definition`, `textDocument/typeDefinition`,
//! `textDocument/completion`, `completionItem/resolve`, `textDocument/signatureHelp`, and `workspace/textDocumentContent` for files of the library.
//! Nothing has to be opened or initialized: a file is `play:///main.mos`, and one of the library `mosaic-std:/ui/button.mos`. A `message` with an `id` gets
//! one that has `result` or `error`, and one without it gets nothing. Snippets have one place, `$0`. What the last `check` has found out is used again.
//!
//! # Programs that run
//!
//! With the feature `show` the interpreter and the engine are here too, and a component runs in memory. Times are in ms on one clock, which is
//! that of whoever asks. Places and sizes are in px, from the top left corner.
//!
//! | `do` | Also takes | Gives, besides `ok` |
//! |---|---|---|
//! | `show` | `component`: its name or its path, for one of them in place of the app. `width`, `height`, `scale`, `dark`, `reduced_motion`, `rtl`, `touch` for a device whose pointer is a finger, `language`. Without `rtl`, the direction is that of the language. More about how it looks below. `now`, `epoch`: the time on that clock, and in ms since 1970. `offset`: ms ahead of UTC. `seed` for random numbers | `component`: its path, or `null` for the app. `components`: paths of those that can be shown. `lost`: states that begin again, each with `name` and `why`. Or why not, as from `compile` |
//! | `input` | `events`: what a person did, in order | `used`: whether the program had a use for any of it |
//! | `frame` | `now` | `width` and `height` of the picture in pixels. `areas`: what is different in it, each `[left, top, right, bottom]`. `next`: when to ask again if nothing happens before, or `null`. `printed`: new lines. `stopped`: why the program doesn't go on, `message` and a place |
//! | `at` | `x`, `y` | The view that is there, or without them the one with the focus: `file` and the rest of a place in the text, and `area`, `[x, y, width, height]`. Nothing if there is none |
//!
//! `show` starts a program: its `app`, or without one the component from before or the last one. If the same runs already, it goes on with its new code and its new look, and its state stays where that
//! still fits. A `frame` also says what the program wants, if it does: `cursor`, the name of a pointer; `copy`, a text for the clipboard; `paste`;
//! `open`, an address; `title`; and `field`: `false`, or where text is written now: `x`, `y`, `height`, `kind`, `multiline`, `text`, `selection`.
//!
//! `event` is `down`, `move`, `up`, `cancel` or `leave` for a pointer, with `x`, `y`, and maybe `kind`, `id`, `button` and `pressure` as browsers have
//! them; `wheel` with `x`, `y`, `dx`, `dy`, `precise`; `key` with `key` as browsers call it, `base`: what it types without Shift and Alt in Latin letters, `repeated`, and `command` if the key for shortcuts is held;
//! `text`, `compose` and `paste` with `text`; `focus` with `has`; `shown` with `is`, false while nobody can see the page; `resize` with `width`, `height`, `scale`. Those of pointers and keys have a `time`, and
//! `shift`, `control`, `alt` and `meta`.
//!
//! `show` also takes what `mosaic render` does: `size`, `"390x844"` or `"390"` for as high as what is in it; `theme`; `locale`; `text_scale`; `props`, the
//! values of properties by their names; and `with`, what plays a service: `{"http": "FakeHttp"}`.
//!
//! Nothing outside is there for the program: requests to the network find no connection, files aren't there, and what it stores is gone with it.
//!
//! With `stage: true` it is on a stage, for somebody who writes it: properties have values that are made up, services that nothing provides are
//! played by the program's own stand-ins, and other questions stay without an answer. Files with errors that the component doesn't need are left out. The answer has more then:
//!
//! | | |
//! |---|---|
//! | `has_app` | Whether there is an app, too |
//! | `choices` | `themes`, with those of the program first. `languages`, first the one of the texts in the code. `props`, each with `name`, `type`, `kind` (`bool`, `number`, `text`, `case` or `json`), `options` of a `case`, `value` if JSON can say it, `is_given`, and `is_made_up`. `services`, each with `name` and `by`: what can play it |
//! | `stand_ins` | Each `service` that is played, and `by` whom, or `null` if nobody answers. A `frame` has it, too, when somebody new has asked in vain, with all such questions in `unanswered` |
//! | `left_out` | Files with errors that what is shown doesn't need. Inside of functions and views that it doesn't use, nobody looks for errors |
//! | `wrong` | Properties that couldn't have the value in `props`, each with `name` and `why` |
//!
//! # When it stops
//!
//! A mistake in the compiler, or a program that needs more stack than there is, stops the module in the middle of its work.
//! What is in it then can't be trusted: make a new instance. `wasm` says how to read the reason.

#![deny(unsafe_code)]

mod changes;
mod compile;
#[cfg(any(feature = "show", feature = "web"))]
mod components;
mod places;
mod play;
#[cfg(feature = "show")]
mod show;
#[cfg(target_family = "wasm")]
mod wasm;

pub use changes::{Change, changes};
pub use compile::Page;
pub use play::{INTERFACE, NewText, Play, Result};
