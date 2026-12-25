# review-2

Status: working
Updated: 2026-12-25 09:10 UTC
Paths: the report, and corrections of up to 20 lines

Goes on from [`review`](review.md).

## Done

Read, three times each: `corrections-2`, `language-2`, `same-release`, `effects`. Not `pixel` and `clip_path` in the generators for the web and C, which `effects-2` is writing.

Corrected, one commit each, with a test:

- `mosaic check` stopped with "mosaic itself is broken" when a `draw` or a `layout` used `self.width` or `self.height`. Seen running.
- Many strings such as `#"""b"""` that don't end made reading a file quadratic: 6.8 s for 16,000 lines, and 0.4 s for as many of `#"b"`. So did 64,000 times `#"b", ` on one line: 54 s. Seen running.
- Sizes such as `9007199254740.993kb` were only exact up to 2⁵³ bytes. Seen running.
- The name of a function that needs the size of its component, given away as in `[2, 3].any(wide)`, didn't make a condition wait. So the wrong views were made first, for the width of the window. Seen running.
- On the web, a component that uses only its width was told of heights as well, and each of its roots told it on its own. So a width could come a frame late, and one that goes back and forth ended with `turn.endless`. Traced in the code.
- Try had no browser, so the tests of `mosaic_js` for the web left themselves out without a word. With one, the scenarios of the model didn't start, because two of them have `layout.cyclic` on purpose.

Tried without finding anything: changes through type parameters, `null` in maps, `?.` before changes with values that change the place or wait, the order of operands, private members across modules, services that leave values open, raw strings with CRLF; kernels with whole lists, lists of lists and wrong counts; empty pictures, pictures of negative width, and functions for pixels that stop; pictures that are larger than a texture of the card, and too many of them.

## How it was tested

## Questions

1. **A cleared optional with a default comes back.** Chapter 4 says that `none` is left out, and that a field which isn't there gets its default. With both, this shows `Ana`:

   ```mosaic
   struct Settings { name: string? = "Ana" }
   component Page {
     Text(json.decode<Settings>(json.encode(Settings(name: none))).value?.name ?? "nobody")
   }
   ```

   Whoever stores settings with `json` can't clear such a field: at the next start it is filled again.

   My answer: write `null` for a field that is `none` if its default is something else. Reading takes `null` for `none` already. Files that are written today stay readable, and nothing changes for fields without a default or with `= none`. Only a field of the type `Json?` can't be told apart that way, because `null` is a value of `Json`. Places: `04-types.typ:649`, `mosaic_interp` `json/write.rs:112`, `mosaic_js` `code/json.rs:298`, `mosaic_c` `types/json.rs:245`.
2. **What is `self.width` in a `draw`, a `layout` and a `gesture`?** The specification only speaks of components. The checker takes it everywhere. In C it is the width of the view in all three, in the interpreter in the first two, and on the web always that of the window. The shortest program:

   ```mosaic
   draw Dot { func paint(canvas: Canvas, size: Size) { canvas.fill_circle(size.center, self.width / 4, #ff0000) } }
   component Page { Dot(size: 20px) }
   ```

   My answer: an error in all three. `paint` and `pixel` get the `size`, `arrange` gets the limits, and a layout that asks for its own size can go round in circles.

## For others

By crate, the worst first.

- `mosaic_c`, `mosaic_rt`: if the root of a component is replaced, the new one is watched as if nothing had been told before (`pieces.rs:396` and `:443`, `scene_api.rs:200`). So an instance can hear of several sizes in one frame. It should be `Scene::watch_size_after`, as in `mosaic_interp` `runtime/make.rs:500`. `spec/model/scenarios/a_root_that_is_replaced.mos` shows it, but no test runs the scenarios with C. Traced in the code.
- `mosaic_check` `shaders.rs:229`: a picture that is read through a trait is not found. With `trait Bright { func bright() -> float }`, `extend image: Bright { func bright() -> float = self.value(0.1, 0.2) }` and `func any<T: Bright>(x: T) -> float = x.bright()`, `Text("${any(sky)}")` passes the check and stops the program with `program.unsupported`. It should be `gpu.unsupported`. Seen running.
- `mosaic_shader` `lower/stmt.rs:110`: loops with up to 1,024 known rounds aren't counted, also inside of loops that are. So `for i in 0..<60000 { for j in 0..<1000 { … } }` makes 60 million rounds for a pixel on the card, where chapter 11 stops at 65,536 with `gpu.too_long`. `lib.rs:52` says that small loops aren't counted, but chapter 11 doesn't, and this is what the limit is for. A counted round should add those of the loops inside, but not when they end early with `break`. Traced in the code.
