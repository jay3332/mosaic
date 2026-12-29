# Web components, step 1

Status: working
Updated: 2026-12-29 21:35 UTC
Paths: `crates/mosaic_js`, `crates/mosaic_tools/src/build`, `crates/mosaic_check/src/{apps/exports.rs,codes}`, `spec/src/chapters/18-interop.typ`, `docs/design/web-parts.md`, `docs/guide`, `skills/mosaic/references/targets.md`, `.github/workflows/try.yml` (for a while)

Step 1 of [web-parts.md](../../design/web-parts.md): `mosaic build --lib --target web` makes elements for any page. Written, and no run has passed yet.

## Done

- `mosaic build --lib --target web` writes `index.js`, `index.d.ts` and `package.json` into `dist/lib-web`. Each exported component is an element with a shadow root: attributes, fields, events, several instances, moved and taken out as section 6 of the design says, checked values.
- `Entry::Parts` (`src/parts.rs`, `src/code/view/guest.rs`), the module `part.js` of the runtime with `GUEST`, and a table of words that are others in a part. Scripts of pages don't get any of it.
- The style sheet for a part (`Options::is_part` in `css/mod.rs`): `m-body` and `.root` in place of `body` and `:root`.
- Refused, with the place in the program: layers and tooltips, `focus.back`, `live`, the size of a text, `lazy`, `shared`, views that are carried, `pixel`, platform views, `window.closing`, `files`, pictures, `router` (`export.service`), properties that are views, more than one language. Fonts of the package are refused by their name.
- `mosaic_check::exports` also names what is exported and can't be used, so that the build can say so.

## How it was tested

Not yet.

## Questions

Decided by the design or as it is simplest for whoever uses an element:

1. A `bool` without a default is `false` until it is given: an attribute that isn't there says no. Every other property without a default keeps the element empty.
2. `undefined` for a property without a default keeps the old value while the component is shown.
3. A default that the component works out itself (`count: int = books.count + 1`) reads as `undefined` from outside until the page sets it.
4. The folder is `dist/lib-web`, so that the library for C in `dist/lib` stays.
5. Dark follows `color-scheme` of `<html>`, for all elements of the package together. An element around the part with another `color-scheme` counts only from step 4 on.
6. A property `title` has to be a `string`, because every element has one.
7. `storage` gets the name of the package in front of each key, and `window.close()` does nothing. `files` is refused, although section 7 of the design has it: it has no name in front yet.
8. Exported functions aren't in the package yet, which is step 2. The build says so.

## For others

- `Parts` in `runtime.rs` is a `u128` already, so there is room for more bits. The design still spoke of 64.
- Whoever adds something to the runtime that uses `document.body`, `document.documentElement` and the like: a test in `code/view/guest.rs` asks whether it does harm in a part. If it does, its name goes into `LATER`.
