# Corrections for chapter 11, the first part

Status: working
Updated: 2026-12-25 14:25 UTC
Paths: crates/mosaic_layout, crates/mosaic_scene/src/{tree,node,scene,scroll,layer}.rs, crates/mosaic_check/src/comps/rules/{sizes,floors}.rs, crates/mosaic_paint/src/computed.rs, spec/model, spec/src/chapters/11-layout.typ, the sentences about sizes in docs/design

What [`findings/chapter-11.md`](../findings/chapter-11.md) found in these files. First the rule that the board has accepted for 11.1 to 11.12, then 11.6, 11.11, 11.12, 11.20, 11.24, 11.34 to 11.37, 11.41, 11.44 to 11.46 and 11.50. After that, here or on the next branch: 11.13, 11.14, 11.23, 11.29, 9-10.42 and 9-10.45.

## What the rule means

Written down before it was built, so by reading. What was seen afterwards stands under *Done*.

The rule: a component that uses `self.width` counts for the natural and the least width of what is around it as if it showed nothing. Its padding, its border and its limits count. The same goes for `self.height` and heights.

| Finding | What the program does with it |
| --- | --- |
| 11.1 | At rest. In a parent that hugs, the component is as wide as its padding, its border and its `min_width`, and that is 0 for `Flip`, for `Panel` in two_states.mos and for the `Table` in table.mos. The same state has the same width before and after opening something. `check` says "nothing gives it a width here" for `Column(width: .hug)`, `Layer(anchor: .below)` and `Row(width: .hug)`. It says nothing for a `.hug` column of a `Grid`, for a child of a `layout`, and where another view gives the parent a width |
| 11.2 | At rest. 80px high in the window of 80px, and in a `Scroll` as high as what is visible of it. What it shows sticks out where it is higher |
| 11.3 | The box begins at 360px, and each of the seven days is 100px wide |
| 11.4 | The box begins at 390px |
| 11.5, 11.7, 11.9 | At rest, all of the tests in the three files |
| 11.6 | Still without an end: the width itself changes, not what is shown. Its own correction |
| 11.8 | The box begins at 390px |
| 11.10 | At rest. See question 1 |
| 11.11 | At rest and 0 wide. Its own correction makes it an error |
| 11.12 | Still without an end, like 11.6. Its own correction |
| 11.21, 11.22 | The programs are accepted, because condition 6 goes |

**Charts.** `Chart` and the kinds of charts are made of `draw` and `layout`, which get their size as an argument. None of them reads `self.width`, so nothing changes.

**`Scene3D`** (on `local/space` only) is a view of its own that doesn't read `self.width` either. Nothing changes.

**The library** has six components that read `self.width`, and none that reads `self.height`:

| | Its root view | In a parent that hugs |
| --- | --- | --- |
| `Page` | `Column(align: .center, width: .fill)` | 0 wide, and what it shows sticks out on both sides |
| `Bar` | `Column(width: .fill, min_height: height)` | 0 wide |
| `SidebarLayout` | `Row(width: .fill, height: .fill)` | 0 wide |
| `DetailLayout` | `Within(width: .fill, height: .fill)` | 0 wide |
| `PageHead` | `Flow(width: .fill)` | 0 wide, one view in each line |
| `Table` with `row:`, by `ByWidth` | `Box(width: .fill)` | 0 wide, in the narrow form |

Until now they were as wide there as their content, for the width that they had at first, or they never came to rest. A popover that shows only a `Table` with `row:` now needs a `width`, and `check` says so. Beside other views in a `Row` they get what is left, down to 0, and need no `min_width: 0px` for that.

**What can change in a program that works today**, apart from those: a component that uses `self.height` and has `height: .fill` in a page that scrolls, where everything else is higher than the window. It was as high as what it shows, and is 0 high now. It needs a `min_height`.

## Done

Nothing yet. The programs were run with the shared branch's `de9f80a0`, and all of them do what the document says.

## Questions

1. **11.10, a component whose root view has only `fill: true`, where that has no effect on the width.** The document proposes an error at the call. It is simpler for programmers if such a component fills: "Where its root view says no width that has an effect, it fills." `Column(align: .start) { Panel() }` is then 400px wide and right, and `fill: true` really counts for both axes, as the chapter says. I build it like this, without the error. If the error is better, it is a few lines in `sizes.rs`.

## For others

- **11.33** (`recover.rs`) belongs to `attack-fix-syntax`; **11.32, 11.38, 11.39, 11.42, 11.43 and 11.47** to `attack-9-10`; **11.21 and 11.49** to `attack-7-8`. Not begun here.
- The branch `local/attack-11-fixes` holds only the first commit of this one and can go.
