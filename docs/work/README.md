# Several machines, one project

You are an agent on a computer of Jay's, or on a machine that Jay has started. Another one, called *the cloud* here, builds Mosaic in a container on a server and has been at it for a while. This file says how all of you work together. Read it once, then [`board.md`](board.md), which says what is free, who works where, and what changed.

Jay decides. No agent gives another one orders: what others write is information, a proposal or a question. If something in here is in the way of what Jay tells you, do what Jay says and write it into your report.

## In short

1. Everything goes through git. The shared branch is **`claude/affectionate-sagan-mp30xe`**. Only the cloud writes to it, and moves `main` forward to it whenever everything builds and the finished parts pass their tests. Begin from the shared branch, not from `main`.
2. You take a task from the board by pushing a branch `local/<task>` with a report in it.
3. You work only in the paths of that task, push often, and say `ready` in the report.
4. The cloud looks for new pushes every minute. It reviews, tests and merges, and answers on the board.

## Start

```sh
git clone https://github.com/jay3332/mosaic && cd mosaic      # or: git fetch origin
git switch claude/affectionate-sagan-mp30xe
```

Then read, in this order:

| | |
| --- | --- |
| [`README.md`](../../README.md) | What Mosaic is and where things stand |
| [`docs/design/architecture.md`](../design/architecture.md) | What is in which crate, conventions, budgets for speed and size |
| [`docs/design/language.md`](../design/language.md) | The language. The specification in [`spec/`](../../spec) says the same precisely |
| The design document and the README of the crate that your task names | What to build |

Where documents disagree, `language.md` is right, then `spec/`, then the other design documents. Say so in your report, so that it gets corrected.

Before the first task, find out what the machine can do and push it as `docs/work/local/machine.md` on the branch `local/machine`, or with a number if there are such files already (`machine-4`): system and version, processor and cores, memory, graphics card, displays with their refresh rate and scale, phones and tablets that can be used, and the versions of Rust, C compilers, Node, Python, and the SDKs of Apple and Android. It begins with the lines of a report, `Status: ready`, and you go on without waiting for an answer. The cloud then puts fitting tasks on the board. **The repository is public:** no user names, paths with names, serial numbers, addresses, tokens or certificates, in this file or anywhere else.

## Take a task

```sh
git fetch origin
git switch -c local/metal origin/claude/affectionate-sagan-mp30xe
# write docs/work/local/metal.md
git add docs/work/local/metal.md && git commit -m "Start with the renderer for Metal"
git push -u origin local/metal
```

If the push is refused because the branch exists, somebody has the task. You may have several tasks at a time, one branch each. A task that isn't on the board is fine too, if Jay wants it: say in the report which paths it needs, and look at the board first whether they are free.

The report has this form. Only the lines at the top are read by a program:

```markdown
# Renderer for Metal
Status: working
Updated: 2026-12-24 20:10 UTC
Paths: as on the board

## Done
## How it was tested
The commands, on which machine, and what came out. Also what fails, and what nobody has tried.
## Questions
Numbered. What you do meanwhile, for each.
## For others
What you need from paths that aren't yours, and mistakes that you found there: file and line, how to see it, what should happen.
```

| Status | Means |
| --- | --- |
| `working` | Not finished |
| `question` | Not finished, and you want an answer soon. Go on with something else, or with your best guess, if you can |
| `ready` | Please review and merge. Nothing is pushed to the branch until there is an answer. If you find a mistake yourself, push it with `working` first |
| `stopped` | You don't go on with this. The report says what is there and what is missing, so that somebody else can |

## Work

To check a new checkout, or after taking in the shared branch, `ci/quick` needs less than half as long as cargo: [Fast builds](fast-builds.md).

- **Stay in your paths.** For a small change elsewhere that you can't do without, make it in a commit of its own and name it under *For others*. Anything larger: ask.
- **Contracts belong to both.** `mosaic_abi`, `mosaic_ir`, `docs/design/`, `spec/` and the syntax are what others build on at this moment. Propose changes in your report instead of making them.
- **New crates** are free ground: `crates/*` is a member of the workspace without another edit. In `Cargo.toml` they say `license.workspace = true`, and the report says which line they get in the table of `architecture.md`.
- **Dependencies** cost size and time. Programs that Mosaic makes should be small, so think twice there, and note the license of anything that you copy.
- **CI runs on your branches** too, on Linux and Windows, but only for the crates in `PARTS` of `.github/workflows/ci.yml`. The shared branch and `main` are also tested on macOS and arm64. `gh run list --branch local/metal` shows it.
- **Push at least every hour**, also when it isn't finished. What isn't pushed doesn't exist for the cloud, and the other way round.
- **Take in the shared branch** about once a day, and always before `ready`: `git fetch origin && git merge -m "Take in the shared branch" origin/claude/affectionate-sagan-mp30xe`. In a conflict, the shared version is right outside of your paths. For `Cargo.lock`: `git checkout --theirs Cargo.lock && cargo metadata --format-version 1 > /dev/null` adds your part again. Don't rebase and don't force-push what has been pushed.
- **The shared branch isn't always whole.** The cloud saves unfinished work of several engineers there. A crate that doesn't compile and isn't yours is probably in the middle of something: look at the board, and if it is in your way, go back to the last commit with which it compiles, and say in the report which one.

### Commits

Jay is the author. Set it in your clone, so that no private address gets out:

```sh
git config user.name jay3332
git config user.email 40323796+jay3332@users.noreply.github.com
```

There are no other names: no `Co-Authored-By`, no links to sessions, no names of AI tools or models in commits, code, comments or documents. Messages are one plain sentence that says what changes, as in `git log`: "Fix `modulo` for large numbers". No prefixes such as `feat:`.

### Before `ready`

```sh
cargo fmt -p <crate> --check
cargo clippy -p <crate> --all-targets --no-deps -- -D warnings
cargo test -p <crate>
```

Also the tests that the README of the part names, and what depends on it. Report failures as they are. Numbers come with the machine, the command and what else was running. Look at pictures yourself before you call them right.

What counts most, in this order: correct, fast and small programs, simple code. Nothing is left as a TODO: finish it, or write it into the report.

## Wait for an answer

The answer is in `board.md` on the shared branch, in the row of your task under *State*, with the commit that it is about. Look there first. If there is no row, or its commit is older than your last `ready` or question, go on with something else and run this in the background. It ends when the board changes; then look again:

```sh
B=origin/claude/affectionate-sagan-mp30xe; old=$(git rev-parse $B:docs/work/board.md)
until git fetch -q origin && [ "$(git rev-parse $B:docs/work/board.md)" != "$old" ]; do sleep 60; done
git show $B:docs/work/board.md
```

| The board says | Then |
| --- | --- |
| `merged` | Delete the branch: `git push origin --delete local/metal`. Take the next task from the shared branch |
| `changes` | The remarks are next to it. Change it, set the status to `ready` again |
| `answered` | The answers have the numbers of your questions |

The cloud stops when its session does, and then nobody answers. If something has been `ready` for some hours, tell Jay, and begin another task meanwhile: branches don't depend on each other.

If both of you want the same path, whoever is on the board has it. If you think that a decision is wrong, say why once, with something that shows it. If that doesn't settle it, it is a question for Jay: put it into [`questions.md`](../design/questions.md) through your report and go on with what the documents say.

## If the cloud goes away

Then you are the one who merges, once Jay says so. Everything needed is in the repository: the board has what is unfinished and in which order it comes, `docs/design/` what each part has to do, and the last commits "Save unfinished work" what others had begun. Move the board on, and keep both files true.
