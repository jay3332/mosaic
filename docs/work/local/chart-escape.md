# What comes with the pointer closes with Escape

Status: working
Updated: 2026-12-30 09:49 UTC
Paths: std/ui/charts.mos, crates/mosaic_tools/src/audit, crates/mosaic_scene/src/dump/contrast.rs, crates/mosaic_scene/src/paint.rs, examples

## Done

1. **`Chart`**: for a mouse the panel is a `Layer` with `hover_only`, as in `Tooltip`. It comes a moment after the pointer, the pointer can go onto it, and Escape closes it. With keys or a finger it is there at once, as before. Nothing else in `std/ui` that comes with the pointer had this fault.
2. **The audit** sees texts at the pointer that aren't in a layer, cover something and stay after Escape, or go away under the pointer. Messages don't count, and neither does a picture that has texts in front of it anyway.
3. **`jless`**: a line ends with a sign where its letters stand further apart. The chosen line is weaker while the keys go somewhere else.
4. **The other examples** were audited in portions:
   - `uptime`: the note over the response times had the same fault as `Chart`, and the new check found it. It stands beside the moment now, and no longer in the corner on the other side, where the pointer couldn't get to it. Two mistakes of `local/uptime-access` are repaired too: with a finger no note came over a beat, and after Escape it came again for a pointer that rested there.
   - `darkroom`: "Save" was 14 px out of a window of 320 px. One of its tests still expected what a stand-in for files did before.
   - `commander`: rows were 16 px high in a window, also with text at 200 %. They are 24 px there now.
   - `orca`: the names of the devices were outside of a window of 320 px.
   - `glow`: the check mark was wider than its cell, and texts were cut off where their letters stand further apart.
   - `drawing_board`: at 320 px and 200 % the hint lay on the words of welcome.

## False findings that are repaired in the audit, each with a test

- The contrast of a part of a text with a background of its own was measured against what is behind the text.
- The empty part of the box of a text counted as covering something.
- A radio button that shows a drawing was said to have no outline. An icon was already enough.
- What is left of a word beside a panel, in the shadow of the panel, was measured as if it were the word.
- A message that goes by itself, as in `Toasts`, was said to go away because of the pointer.

## Tested

- The tests of each changed example pass, and `mosaic audit` with the build of `c38f31675` finds nothing in `darkroom`, `commander` and `jless`. What is left in `orca`, `glow` and `drawing_board` is under "Questions" or repaired in the audit.
- `uptime` as a whole takes longer to audit than one turn on this machine. A copy with only its dashboard and its chart has no findings.

## Not tested

- No run of the tests in Rust, and none of the whole library, has been made for this branch.
- The last four of these, and their tests, have never been built. The one build of this branch was made before them.

## Questions

- The checkbox in the corner of a picture tile (`std/ui/lists.mos`) covers a bit of the picture while the pointer is there, and Escape doesn't hide it. A layer would take the first Escape from a dialog around it. Not changed, and the audit doesn't report it, because it has no text.
- `glow` and `orca` have the colors of the originals, and some have too little contrast. Shall ports keep such colors?
- `drawing_board`, `orca` and `glow`: nothing shows that the whole board, grid or page has the focus (2.4.7). `drawing_board` says why in a comment. A ring around the whole window would be the simple way.

## Left out

- `glass`, `ray_weekend` and `fluid` weren't audited: they paint for too long for this machine. `checkout` stops at its start without its service, and `sqlime` without its C function.
