# What a struct doesn't know of a JSON object

Status: ready
Updated: 2026-12-30 03:10 UTC
Paths: `std/core/json.mos`, `crates/mosaic_{ir,interp,js,c,check}/**/json*`, `crates/mosaic_check/src/body/{asset,content,func_value,texts,type_args}.rs`, `crates/mosaic_fuzz/src/{program.rs,eval/json.rs,make}`, `spec/src/chapters/04-types.typ`

Entry 167 of [`additions.md`](../../design/additions.md), which is corrected: the type of a field says it, and no argument of `decode`.

## Done

- `json.Rest`, a struct with `values: Map<string, Json> = [:]`. A field with this type gets every name of the object that no other field has, in the order of the text, and `encode` writes them after the fields. This holds for everything that goes through JSON, and for `asset.value` and `markdown.files`.
- A field counts: what the rest has under its name isn't written, also when the field is `none` and left out. The names are compared as they are written, so with `names: .camel` as `tagList`.
- Of a name that is there twice the last value counts, at the place of the first, as in a `Map`. A name with half a surrogate pair is an error in such a struct, because it would be lost. Mistakes are said in the order of the text, those in the rest with their path, such as `b.0.c`.
- Two such fields: `json.two_rests`, where the type is used with something that needs `Codable`, or read from a file.
- Anywhere else, such as in a list, in a case, as `json.Rest?` or alone, it is an object with the names it holds.
- All four that read and write JSON: the interpreter, constants, pages, C. What they make for a struct without a `Rest` is as before.
- The guide, the skill, the specification and the words for `mosaic docs`.

Decided on the way:

- With a type parameter that turns out to be a `Rest`, as in `struct Page<T> { item: T, rest: json.Rest }`, a generic function can't see that there are two. Then the first one gets the names, and the second is an object under its own name. Nothing is lost, and all do the same.
- Numbers in a `Rest` are `float`s, as in every `Json`: 9007199254740993 comes back as 9007199254740992, more than 17 digits are shortened, `1e400` becomes `null`, and `1.0` is written as `1`. The documentation of the type says so.

## How it was tested

- Run 52602206895 on c1899cb85: `mosaic_ir`, `mosaic_check` (with `update=true`), `mosaic_interp`, `mosaic_bind` and `mosaic_tools` passed.
- Run 52632455516 on `local/four-together` at 3c4d62600: `mosaic_fuzz` passed. In `mosaic_js` the library test `json` failed: the helper `again` of the tests showed the message for a text that isn't JSON, for which every browser has its own words. The helper no longer shows it. No run has passed with this yet.
- Not run: `crates/mosaic_c/runtime/tests/json.c`, and `docs/guide/check.py`.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Questions

- Should numbers that a `float` doesn't hold survive? A new case of `Json` for them breaks every `match` that names all cases. Keeping the text of each number beside its value costs memory for every `Json`, and `==` would need a rule for `1.0` and `1`. Pages would need a reader of their own, because `JSON.parse` gives the text of a number only in newer browsers.

## For others

- `Rest` is in the prelude like everything in `core/json.mos`. After the switch to imports it is `json.Rest` only, as it is written everywhere here.
- `crates/mosaic_c/runtime/tests/json.c` has cases for the new functions. Only `run.py` runs them, which is a part of CI and not of a Try.
