# Three mistakes in C that random programs found
Status: ready
Updated: 2026-12-28 12:54 UTC
Paths: crates/mosaic_c/src/code/{assign,place,expr}.rs, crates/mosaic_c/runtime/tests/fake_scene.c, two programs in crates/mosaic_fuzz/corpus

On top of `local/works`. Found by 9,000 random programs each with GCC, as works on threads and as development builds.

- **`xs[f()] += y` ran `f` twice** when `y` could do something, too, such as call a function that isn't inlined. Mostly development builds were wrong. The indexes are now evaluated once and kept before the place is followed a second time, and also when `y` can change what they are made of.
- **`json.encode<bool?>(flag)` with a `bool` didn't compile**: the address of a `bool` isn't one of a `bool?`.
- The stand-in for Unicode in the tests: `ÿ` has an upper case, the letters from U+A000 to U+A48C are letters, and a joiner only joins signs, no digits.

Both programs are in the corpus of `mosaic-fuzz`: wrong before, right now. The golden files are the same. Two of the programs for GCC wanted more than 1 GB of memory, so two thirds of that part haven't run.
