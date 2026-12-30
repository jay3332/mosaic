# Agents see and use a program that is running, second part, on today's state
Status: ready
Updated: 2026-12-29 23:47 UTC
Paths: `crates/mosaic_live`, `crates/mosaic_tools/src/{live,stage}`, `crates/mosaic_preview`, `crates/mosaic_interp/src/{runtime,tools,testing}`, `crates/mosaic_mcp`, `crates/mosaic_cli`, `docs/design/tools.md`, `skills/mosaic`

This goes on from `local/live-2`, which stopped on 25 December. Its report is `docs/work/local/live-2.md`.

## What was there at the start
**None of `local/live-2` is in `local/joined`.** It left the common state at `8077f5c7c` (25 December, 20:20 UTC). Since then it has 16 commits of its own besides merges, 9 of them only change its report, and no subject of them is in `local/joined`:

| Commit | What | Today |
| --- | --- | --- |
| `365ab73be` | The views of an answer are read one by one from its text (`Reader` in `mosaic_base::json`) | missing, still wanted |
| `0e55da7e6` | `Scene::is_placed` | missing, still wanted |
| `c73b860f1` | How names find each view only for `try` | missing, still wanted |
| `703fcec59` | Contrasts with two pictures instead of three | missing, still wanted; `contrast.rs` has changed since |
| `76e83e30c`, `3bdc3b56e` | `wait text`, `wait gone`, `wait idle`, never compiled | missing, still wanted |
| `35581bec6` | Follows several windows and work in the background | belongs to `wait` |

What its plan names, and what there is today:

| Step | Today |
| --- | --- |
| `mosaic log` | Not there. The journal notes only while a tool is attached |
| `wait` | Only a time |
| Passwords | A field is told with one `•` for each letter. The state bound to it is told as it is |
| Title of the window | Not there, and nobody can put tools out |
| After an edit | `try` doesn't wait. `is_old` says that files have mistakes |
| Terminals by cells | Not there |
| `mosaic mcp` | It has `tree`, `render` and `why` for components. `try`, `apps` and `state` aren't there, neither for components nor for programs that run |
| Files through the door for `--follow` | Not there |

**Way chosen: a merge.** Five files collide, each in a few lines, so nothing has to be written anew. One change of the branch is in `mosaic_scene/src/input`, where another machine works: it goes elsewhere.

## What is done
1. **The work of `live-2` is merged**: `wait text`, `wait gone`, `wait idle`, faster contrasts, answers that are read view by view. `Scene::next_for_pointer` is in `frame.rs`, so `mosaic_scene/src/input` is as it was. It includes scroll bars that are about to go away, so `wait idle` after a scroll takes until they are gone.
2. **`wait`** works on a stage and in a program that runs. Two rules are new. On a stage, `wait text "Saved" 200ms` lets these 200 ms pass even if the next timer is later, so the answer is about that moment. And a timer that is due after the time counts as something that goes on if its code has come back to it already, such as a clock that counts down.
3. **Passwords.** `mosaic_interp/src/runtime/secrets.rs` remembers what was in fields for passwords, and which states are bound to them (`secrets/bound.rs` finds these in the program, through properties, computed values, parts of a struct and services). `Secrets::hide` takes that out of a text. `mosaic_tools/src/live/secrets.rs` goes through a whole `Moment` with it, at the end of whatever answers: a stage, and `mosaic run`. `try`, `why`, `profile` and `--after` write their actions without what was typed, and `why` its values. The rules are in `docs/design/tools.md`, "Passwords".
4. **`mosaic log <program> [--since 30s] [--json]`**: `mosaic_tools/src/live/log.rs` keeps the lines, `mosaic_tools/src/stage/logged.rs` writes them. `mosaic_live` has the new words `Question::log` and `Moment::log`, and is at `WORDS` 2.
5. **Title and end.** While a tool is there, and five seconds more, the title of each window ends with "(used by a tool, Shift+Escape ends that)". Shift+Escape is only taken from the program then.
6. **After an edit**, a tool that comes gets its first answer after somebody has looked at the files once more (`Order::Look`, `News::Looked` in `source.rs`). It waits ten seconds for that at most.

## What was decided, and why
- **Text is hidden, not a place.** A password goes on from its field to states, requests, printed lines and other fields. Rules for each of these would always miss one.
- **A program notes what happens from the first look of a tool on, and until ten minutes after the last one.** The design said that a program does nothing for tools while none is there, and that `log --since 30s` shows what a person did. Both can't be. This way, a program that no tool has ever looked at still pays nothing.
- **The log keeps words and no values**, because a list from each frame of a game would stay in memory otherwise.
- **`wait text` with a password finds nothing**, so nobody can find one out by asking.

## Decisions for the owner
- Whether `mosaic run` should always note what happens, so that `log` works also for what was before the first look. What that costs isn't measured.
- Whether Shift+Escape is the right key to end it, and whether tools should get in again without a new start of the program.
- Whether pictures should show a fixed number of dots. `mosaic render` shows as many as there are letters, as the window does.

## How it was tested
- `mosaic_tools/src/stage/trying/tests/secrets.rs` types a password into a program that sends it on, prints it, stores it, asks a server for it, puts it into a list, into a service and into the message of a stop. No part of it may be in the text, the JSON, or anything that a program answers to a tool: views, states, events, the log, what is selected, copied or typed once more elsewhere, a guess with `wait text`, an action that can't be done, `why`, `profile`, `--after`, and after an edit that makes the field an ordinary one.
- `mosaic_preview/src/shown/tests/live/{secrets,log,wait}.rs` do it with a person at the window and a tool at the socket: also the title, Shift+Escape, late frames, and an edit just before an action.
- `mosaic_cli/tests/program/running.rs` starts `mosaic run --hidden` and looks for the password in the answers of `log`, `tree`, `state`, `try`, `render`, `why` and `profile`, as text and as JSON. `mosaic_mcp/tests/server/seeing.rs` does it for `tree`, `render` and `why`.
- All tests of `mosaic_scene` and `mosaic_interp`, and `mosaic_tools --lib`, ran before the last merge. After it: `cargo check --workspace --tests`, `mosaic_live`, `mosaic_mcp`, `stage`, `live`, `why` and `profile` of `mosaic_tools`, the commands above, and `mosaic_preview --lib`.
- An answer with 1,335 views takes 6.6 ms for `try` and 9.8 ms for `tree`, with passwords looked for. On a computer that others use at the same time, so this is only roughly right.

**Not tested**: a real window (its title, Shift+Escape on a real keyboard, late frames on a real screen), Windows and macOS. The tests for them are `gh workflow run try.yml --ref local/live-2-now -f system=windows-latest -f crates='mosaic_live mosaic_tools mosaic_preview mosaic_cli mosaic_mcp'`, and the same with `macos-latest`.

## What is open
- What a program makes of a password (a length, a hash, capitals) is told, and so are the dots in pictures. Passwords of up to three letters are only hidden where they are a value by themselves.
- Terminals: `tree` and `render` by cells, and a sign there that a tool is in the program.
- `mosaic mcp` has no `try`, `apps`, `state` and `log`, neither for components nor for programs that run. So `log` isn't there either.
- Late frames are only noted in windows, not in a terminal and not with `--hidden`, which paints nothing by itself.
- `wait idle` doesn't know of what scenes in space do since today: things that move in them, and pictures that are painted beside the program. It can end before those do. Nobody has tried it.
- `mosaic record`, pages, programs from `mosaic build --inspect`, and files through the door for `--follow`.
- What people will have trouble with (`problems` of `tree`) isn't in the log: to find it, the whole window is painted.
