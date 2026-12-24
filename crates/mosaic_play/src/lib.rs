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
//! | `do` | Also takes | Gives, besides `ok` |
//! |---|---|---|
//! | `version` | | `version`, `interface` (a number that grows with changes that old pages wouldn't understand), `web` (whether `compile` can work), `requests` (every `do` there is) |
//! | `files` | | Nothing. It only sets `files` |
//! | `check` | `limit`: how many problems are listed, 50 without it. `first`: the path of a file whose problems come first | `errors`, `warnings`, `fixable`, `diagnostics`, and `omitted` if there are more |
//! | `fix` | `likely`: also makes fixes that are guesses | `fixed`: what was done. `changed`. The rest as from `check`, about the new text |
//! | `apply` | `edits`: those of one fix | `changed` |
//! | `format` | `file`: only this one | `changed`. For files with syntax errors, which stay as they are, `errors`, `warnings` and `diagnostics` |
//! | `outline` | `file`: only this one | `name`, `files`, each with `declarations` |
//! | `explain` | `code`: `type.mismatch` | `code`, `severity`, `title`, `text`, `wrong`, `right` |
//! | `compile` | `dev`: readable code. `run`: a function without parameters that the page calls; for a program without an `app` it is `main`, if nothing is said | `html`, `css`, `js`, `page`, `packages`, `run`, `sizes`, or why not: `diagnostics`, or `reason` and `missing` |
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
//! # When it stops
//!
//! A mistake in the compiler, or a program that needs more stack than there is, stops the module in the middle of its work.
//! What is in it then can't be trusted: make a new instance. `wasm` says how to read the reason.

#![deny(unsafe_code)]

mod changes;
mod compile;
mod places;
mod play;
#[cfg(target_family = "wasm")]
mod wasm;

pub use changes::{Change, changes};
pub use compile::Page;
pub use play::{INTERFACE, NewText, Play, Result};
