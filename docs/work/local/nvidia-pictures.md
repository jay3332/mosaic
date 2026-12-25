# Pictures that are read through a trait
Status: working
Updated: 2026-12-25 15:05 UTC
Paths: `crates/mosaic_check/src/shaders.rs`, a case in `tests/cases/drawing.txt`

A finding of [`review-2`](review-2.md), which the board gives to `nvidia`.

## Done
Only `pixel` and the functions that it calls may read a picture with `at` and `value`. The checker found out who calls whom, but a call of a function that belongs to a trait has no
function yet: which one it is depends on the type. So these passed the check and stopped the program with `program.unsupported`:

```
trait Bright { func bright() -> float }
extend image: Bright { func bright() -> float = float(self.value(0.1, 0.2)) }
func any<T: Bright>(x: T) -> float = x.bright()
component Page { property sky: image; Text("${any(sky)}") }
```

The same went through with a function that the trait itself has, with a lambda in a generic function, with a component for any `T: Bright`, and with `sorted()` for a type whose
`compare` reads a picture. All of them are `gpu.unsupported` now, at the call in the program, and the message marks the place that reads the picture:

```
error[gpu.unsupported]: pictures can only be read in `pixel`
2 | extend image: Bright { func bright() -> float = float(self.value(0.1, 0.2)) }
  |                                                       -------------------- a picture is read here
4 | component Page { property sky: image; Text("${any(sky)}") }
  |                                               ^^^^^^^^
```

If a function that reads a picture belongs to a trait, the check looks a second time, at the program with all types filled in, as constants and calls that are computed ahead do
already. That happens only then, and only if there is no other mistake, so nobody else waits for it. A `draw` whose `pixel` reads its picture through a trait is as right as
before.

## How it was tested
- On GitHub, all tests of `mosaic_check` ([run 51796066121](https://github.com/jay3332/mosaic/actions/runs/51796066121)), with format and clippy, which say nothing. The new case is "pictures through a trait" in `tests/cases/drawing.txt`, with the five ways above and with uses that are right.
- **That run is red, because seven other cases differ. They do so on the shared branch, too** (`de9f80a08`): "alternatives", "a function with a type that does not exist", "the result of a function for
  a trait", "a shader and vectors", "the largest item of a list that may be empty", "a type that does not fit the value…" and "a wrong value that nothing else follows from". Their
  expected texts are empty or older than the checker. The command of the shared branch says the same about each as the one of this branch, and nothing else fails.
- All 23 programs of `examples` and `crates/mosaic_js/tests/programs`: the same messages as before.

## Questions
None.

## For others
Nothing.
