# What the last long runs of random programs found

Five hunts ran for 3.2 hours on 25 December, until everything stopped: 314,000 programs, with `mosaic_fuzz` as it was at about `1f80cd5ba`. **Nobody has looked into these findings, and none was tried again with the newest state.** Some can be mistakes of the generator. One program for each kind:

```sh
cargo run --release -p mosaic_fuzz --features js,c -- show pure 35012415
```

**Look at these first**, because a program does something wrong without a word:

| Kind | Seed | What was seen |
| --- | --- | --- |
| `pure` | 35012415 | C prints something else than the interpreter |
| `ui` | 15003304 | The interpreter prints something else than expected |
| `ui` | 15115044 | The same program in a window prints something else |
| `ui` | 15039966, 15032397 | One way to run it stops with `int.divide_by_zero`, and another one doesn't |
| `pure` | 25015875 | The page stops with `list.index`, and the interpreter doesn't |
| `pure` | 25001079, 35000731; `ui` 15045098; `changed` 45001076, 45014198 | The checker accepts the program and gives a typed form that isn't valid (`invalid IR`) |

**Then these:**

| Kind | Seed | What was seen |
| --- | --- | --- |
| `pure` | 35032330 | C stops with `program.out_of_memory`, where `list.too_long` is right |
| `pure` | 35007386, 35011199 | C: "0 blocks aren't freed", and the process ends with status 0. Probably the comparison and not the program |
| `pure` | 25019717 | The page ends with the browser's `RangeError: Invalid string length` |
| `ui` | 15083633 | `syntax.interpolation` for text that the generator meant as it stands |
| `ui` | 15089520 | `type.unknown` for a list whose items follow from what is around it |
| all | 15095336, 25002513, 35001674, 45007487 | `const.stops`: the generator writes constants that stop. It is refused rightly, but it hides what comes behind it |
| `mistakes` | 55000639, 55029801 | Nothing is said about a mistake of `type.missing_else` and of `access.focus_ring` |
| `mistakes` | 55054250, 55037730, 55002542 | `type.missing_else` is told as `generic.bound`, at another place, or more than once |
| `mistakes` | 55015660, 55054265, 55052752, 55003330, 55083581, 55002607 | A second message for one mistake |
