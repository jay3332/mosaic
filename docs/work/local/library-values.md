# Enums, optionals and lists for programs around a library

Status: ready
Updated: 2026-12-29 06:45 UTC
Paths: crates/mosaic_c/src/views/{border,exports}.rs, crates/mosaic_c/src/exports.rs, crates/mosaic_rt/src/{embed,stop}.rs, crates/mosaic_c/runtime/include/mosaic/view.h, crates/mosaic_c/tests/library, spec/src/chapters/18-interop.typ

*Whole* 52447904835 passed in all its parts with this in it, on deb91a294 of `local/joined`.

By the eighth machine: items 8 and 9 of the list in `embed.md`, on top of `local/library-view`.

## Done

- **Properties, events and functions of a library can have more types**: enums without payloads (`music_kind` with `MUSIC_KIND_SONG`, …), optional numbers, `bool`, enums and structs (a pointer, or null for `none`), and lists of texts, enums and structs. Structs can have enums and optionals in them. Chapter 18 of the specification says how.
- **Everything is looked at before anything changes**: a number that no case has, a text that isn't UTF-8, null, or a value that a refinement doesn't allow, also in an item of a list or behind an optional. The function gives `false`, and the property keeps its value.
- **Two types with one name in C** (`a.Place` and `b.Place`) are an error `export.name`. Before, the header declared both.
- **`mosaic_on_stop`**: a function that hears code and message before the process ends with 70, so that the program around the library can save. Nothing of the library runs any more then.

## Can't cross

- Lists in lists, in structs and in optionals, and maps, sets and enums with payloads.
- As the result of a function: lists, and optionals that aren't texts. Nobody would own what the pointer leads to.
- In an event: a list of structs with optionals in them that aren't texts.

## How it was tested

`use.c` sets, reads and gets every kind of value, also wrong ones in every place, and hears a stop. On Linux with the shared library; the static one with sanitizers can't run here. The header of a small library is compared as a whole.
