# Measure on a quiet Mac

Status: ready
Updated: 2026-12-25 08:34 UTC
Paths: `bench/machines/`

## Done
[`bench/machines/macos-m1-max.md`](../../../bench/machines/macos-m1-max.md): the budgets of the design, layout, scene, painter, solver, glass on the card, the interpreter before and after `quick-interp`, and a first impression of AppKit and SwiftUI. Each budget that could be measured is met; none is missed, so nothing was profiled.

## How it was tested
Two passes of three runs with nobody at the computer. Most of Mosaic's own numbers in the tables stay within 5% between the runs. A window of another width differs by 7%, changing the theme by a third, and the first frame with shaders by far more.

## Questions
1. `measure.mjs` asks for a load average of 2 or less. On this Mac it never fell below 12, although 77% of the processor was idle and nothing of ours ran. I propose to ask for idle processor time instead, 75% or more before each program.

## To go on
- Checking 100,000 lines: `mosaic_check/examples/speed.rs` is there and wasn't part of the runs. Checking again after one line, proving a component, hello world in size and memory: look for or write what measures them. `mosaic build` comes first for the last two.
- Mosaic's own counter, todo and rows in `bench/native`, so that something is compared.
- Why the interpreter starts with a third more instructions than before.

## For others
- Nothing outside the paths was changed.
