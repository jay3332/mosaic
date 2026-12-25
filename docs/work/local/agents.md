# The server for coding agents
Status: ready
Updated: 2026-12-25 01:30 UTC
Paths: this report, the new crate `crates/mosaic_mcp`, and small commits where its commands are registered

## Done

**`mosaic mcp [folder] [--http <port>]`**, a server without a framework and without new dependencies.

- It speaks the revision of the protocol that is current today, 2026-07-28, in which every request stands for itself, and the older ones that begin with `initialize`: 2025-11-25, 2025-06-18 and 2024-11-05. 2025-03-26 is left out because it wants several messages at once in one; its clients are offered 2024-11-05.
- The tools are `docs`, `outline`, `check`, `fix`, `explain` and `icons`. `check` has a shorter form than the command. `docs` also takes several names with commas, and the guides, for agents that show neither resources nor skills to their model.
- The skills are resources, `skill://mosaic/SKILL.md`, and are there in the way of the official extension for skills, too.
- Nothing from outside of the folder gets into an answer: not through paths, links, dependencies, `source` in `mosaic.toml` or a linked `mosaic.lock`. In a home folder or `/`, tools with a path refuse to work.
- HTTP listens at 127.0.0.1 alone and checks `Host` and `Origin`.
- Pictures have their place: a tool answers with a list of blocks. The README of the crate says how to add one.

**`mosaic skills [--install <folder>]`** lists the guides, or copies them into a project or a home folder: into `.agents/skills` and `.claude/skills`, and into `.junie/skills` and `.cline/skills` if `.junie` or `.cline` is there. Running it again replaces copies of an older version, and leaves alone what somebody has changed. A folder that is called `skills` is taken as it is, for all other agents.

Where agents look, from their own documentation in December 2026: `.agents/skills` for Codex, Cursor, Gemini CLI, Antigravity, GitHub Copilot, OpenCode, Goose, Zed, Kiro, Devin and Amp; only `.claude/skills` for Claude Code; only their own folder for Junie, and for Cline outside of projects. Visual Studio Code uses the folders of the agent that runs in it.

Not done: `render`, `tree` and `try`, which wait for `seeing`, and `test`, `prove`, `diff`, `why` and `explore`, which don't exist as commands.

## How it was tested

On an Apple M1 Max with macOS 26.3.1, with the development build, while other tasks kept the computer busy (a load of 80 to 100 on ten cores). Not on Linux or Windows: CI doesn't build the crates that this one needs.

- `cargo test -p mosaic_mcp`: 48 tests pass. Broken, huge (50 MB), partial and simultaneous requests (400 at once, and 16 connections), canceled ones, clients that disappear, ways out of the folder, foreign `Host` and `Origin`.
- `npm test` in `crates/mosaic_mcp/tests/client`: 36 tests pass with the official clients `@modelcontextprotocol/client` 2.6.0 and `@modelcontextprotocol/sdk` 1.32.3, over both transports.
- The official conformance tests (`@modelcontextprotocol/conformance` 0.2.0, over HTTP): 77 checks pass and 31 fail with 2026-07-28, 35 pass and 24 fail with 2025-11-25. I read the reason of each failure: all are about tools and resources with fixed names that only the example server of these tests has, or about prompts, completion, elicitation, subscriptions to resources and levels of logging, which this server doesn't offer.
- `cargo test -p mosaic_cli`: 47 pass, 1 fails. `cargo test -p mosaic_package`: 50 pass. The one that fails is `edit::new_packages_have_no_problems` (there is no name `Router`), and it fails in the same way on `74f8a4ec`, before my work.
- `mosaic skills` ran only in temporary folders, with `HOME` changed.
- Broken on purpose, the server answers the request that it breaks at, says what happened on standard error, and ends with 3. That was tried by hand.

Tokens (o200k, `npm run tokens`), counted without the hints that only clients read:

| What | Tokens |
|---|---|
| All six descriptions, in every request | 382 |
| Instructions, in every request | 67 |
| `check` with 11 problems | 671. The command says the same in 945, and in 1,084 with `--json` |
| `docs Button`, `docs View` | 246, 1,115 |
| `skill://mosaic/SKILL.md` | 1,645 |

No answer is longer than 32,000 bytes. Before, `fix` had 104 KB to say about a package with 1,000 files.

Time in a package with 1,000 files: 121 ms for the first `check`, 52 ms (median of 50) when nothing has changed, about 100 ms after a change in one file, 96 MB of memory.

**A program built with the server alone**: expenses with categories, undo, a dialog and storage, 3 files, 190 lines. 30 calls, 15,300 tokens, 10,900 of them for guides. `check` found 6 mistakes at first, and none after one `fix` and one edit. Whether the program works isn't known, because nothing here can run a program with an `app` and components from the checker yet. What I stumbled over, and corrected:

- The guides name each other `references/layout.md` and "the skill `mosaic-design`". `docs` found something else under these names, and gives the guides now.
- In an empty folder, the message named only a shell command. It says what to write now.
- One question with 400,000 words kept the server busy for minutes. Texts have 1,000 letters at most now.

What I stumbled over and couldn't correct is below.

## Questions

1. Should `--http` want a secret word? Now everybody with an account on the same computer can use the server while it runs, and read the project through it. I'd leave it so, because `--http` is rare and the README says it.
2. `--install` writes into `.claude/skills` as well, so an agent that reads both folders finds each guide twice. Is that all right? The other way is to ask for the agent.

## For others

**Commits outside of my paths**: the commands in `mosaic_cli` (`src/commands.rs`, `src/commands/agents.rs`, tests in `tests/program/agents.rs`), `mosaic_mcp` in the workspace, and `mosaic_package::sha256`, which is public now.

**`docs/design/architecture.md`** has the line for `mosaic_mcp` already.

**Proposals for `docs/design/tools.md`**: `mosaic mcp [folder] [--http <port>]`; `explain` in the list of the server's tools; and with `mosaic skills`: "`--install` takes a project or a home folder, and replaces only what it has written itself".

**The checker**:

- **`check` says "no problems" about mistakes in `test`, `spec` and `app`**, because it doesn't look into them yet. `test "a" { expect undefined_name }` is enough. The board has it. Until it is done, an agent believes that its tests are right.
- **A certain fix makes a program stop.** In `(old.map(e => e.id).max() ?? 0) + 1`, `type.not_optional` removes `?? 0`, and then `max()` stops the program when the list is empty. Who writes `??` expects that something can be missing, so the fix should be likely at most, or say what `max` does.
- A name that `IconData` doesn't have gets the first twelve icons of the alphabet. The nearest by meaning, as in `mosaic icons`, would help.
- `RowList { … }` gives three errors for one mistake.

**The skills** tell agents to use `tree`, `render`, `try`, `diff` and `why`, which don't exist yet.

**`mosaic docs`**: the example for `Row` is `Row("")` from `examples/ports/kilo`, where `Row` is something else. Examples come with paths in the repository of Mosaic, which nobody has who installed it.

**`mosaic_interp`**: `cargo run -p mosaic_interp --example tools` stops with "no property padding", and with `--features check`, the test `text` in `tests/library.rs` fails (`Short?` compared with a `string`).
