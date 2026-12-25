# `Scene3D` in the language
Status: working
Updated: 2026-12-25 07:52 UTC
Paths: `docs/design/space.md` first; later as on the board

## Done
One design out of two that were written independently: [`space.md`](../../design/space.md), with the six programs in it. It still gets shorter.

## How it was tested
- The library was written as declarations with empty bodies, and the six programs against it. `mosaic check` accepts all of them, apart from two planned changes: things take `at` by themselves, and `asset("….glb")` is a model.
- `spec/check_grammar.py` accepts all files, and `mosaic fmt` changes nothing in them.
- The formula for the distance of the camera was compared with a search in 1,000 random cases. The largest difference is 4 in 10 million.
- Two functions for materials translate into a shader when a `pixel` calls them.
- Not tried: running the programs, and any picture.

## Questions
None yet.

## For others
Nothing yet.
