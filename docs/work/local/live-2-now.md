# Agents see and use a program that is running, second part, on today's state
Status: working
Updated: 2026-12-29 22:27 UTC
Paths: `crates/mosaic_live`, `crates/mosaic_tools/src/{live,stage}`, `crates/mosaic_preview`, `crates/mosaic_interp/src/{runtime,tools,testing}`, `crates/mosaic_mcp`, `crates/mosaic_cli`, `docs/design/tools.md`, `skills/mosaic`

This goes on from `local/live-2`, which stopped on 25 December. Its report is `docs/work/local/live-2.md` on that branch, and here once it is merged.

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
