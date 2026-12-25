# Contents out of files, computed paths, and titles of pages

Status: working
Updated: 2026-12-25 17:20 UTC
Paths: `crates/mosaic_check` for `asset` and for what is computed while a program is built, `mosaic_data`, `mosaic_tools`, `mosaic_lsp`, `std/core/{assets,test}.mos`, `std/markdown`, and `page` in `mosaic_js`, `mosaic_c`, `mosaic_interp`

On [the sixth machine](machine-6.md). This is what was left of steps 1, 3 and 7 of [the design](../../design/websites.md#21-in-which-order). It stands on [`library-4`](library-4.md) and has the branches `local/pages-contents`, `local/pages-paths` and `local/pages-files` in it. Those were only for building: this one is the one to join.

## Done

**Step 1, contents.**

- `asset.value<T>("menu.toml")` makes a value of a type out of a JSON or TOML file while the program is built. A mistake is shown at its place in the data file, with the call that reads it. A field of type `image` names a picture, which comes with the program.
- `asset.bytes(path)` has the bytes of a file in the program: static data in C, base64 in JavaScript that is read when it is first needed.
- `[assets]` in `mosaic.toml` names folders outside of the package.
- `mosaic dev`, the language server, stages and previews follow all these files. A mistake in a data file belongs to the module that reads it, so the rest of a program still runs.

**Step 1, computed paths.**

- A path may be anything that the checker can work out: `asset("birds/${name}.jpg")` in a `for` over a constant list, in a function that is called with constants, or in a constant. All files that it can be come with the program, and a missing one is shown with the value that leads to it.
- Constants are worked out with up to 2 million steps. One with more than 50,000 parts stays code that runs when it is first needed, unless its code is as long as the value.

**Step 7, texts.** `markdown.files<T>("posts")` gives one entry for each text in a folder, with its name, its address, its title, its head as a `T` and what follows. Heads are checked by the rules of `asset.value`. Links from one text to another become addresses, pictures come with the program, and a link that leads nowhere is the warning `asset.missing`.

**Step 3, titles of pages.**

- `page(title: …)` works in browsers and in native programs, by the rule of the interpreter: of several components that say a title, the last in the order of the tree counts, and it follows the state.
- The title is in the HTML before the script runs. Each place with a first screen of its own has its own title there.
- `window.set_title` is gone from the library, the generators, the runtimes, the documentation and all examples. Whoever still writes it gets a note that says what to write instead. There is no automatic fix, because the title moves from a handler into the description of the component.
- `view.title` says in a test which title the window has now.

## To go on

`feed` and `facts` wait for steps 2 and 8. The other facts of a page belong to step 8. Step 6, the library without `layout`, waits for `min_width: .hug` and for `pad` below 0.

## How it was tested

To be written with the last full test.

| What | Time and memory |
| --- | --- |
| 1,000 articles as JSON, 990 KB, checked | 0.4 to 0.6 s |
| The same as a program for the web, and in C with `gcc -O2` | 839 KB, 0.5 s |
| 4,100 articles, 983 KB, checked, and in C | 0.5 to 0.7 s, 3.2 s |
| `asset.bytes` of 1 MB | 1.33 MB of JavaScript, 2 s in C |
| One text of 1 MB, read with `markdown.parse` while building | 4.0 s to check, then 0.6 s, 123 MB |
| A folder of 235 texts, 3.0 MB, with `markdown.files` | 0.5 s and 82 MB. With 1,092 links between them 3.7 s and 84 MB |

## Questions

Each has an answer in the branch, and only a no needs something done.

1. `view.title` is new for tests. Is that the right name? It gives the title that the window has, and `""` where no component says one.
2. A constant may take 2 million steps. A folder with a thousand links between its texts needs 2.5 to 3.3 million, and is then computed when the program first needs it. 10 million would cost a second at most.
3. `title` is always allowed in the head of a text, also when `T` has no such field. `tags:` without a value counts as left out. A comment in a head is a mistake.
4. `asset.names("")` and `markdown.files("")` are mistakes, so nobody can take in a whole package.
5. `names.map(asset)` stays a mistake, as does `asset(if dark { … })` with a `state`: the path has to be there while the program is built. For a choice, both pictures are written: `if dark { asset("a.png") } else { asset("b.png") }`.
6. A function of a library that builds a path opens files of the package that calls it.
7. `asset.value` in a function makes the value at each call. In a constant it is made once.
8. A name that is twice in a data file is a warning. So are more items than a tuple has.
9. `..` out of a folder of `[assets]` is a mistake, also if the package has such a file.
10. Pictures of a text keep their name as address, without a hash of what is in them.

## For others

To be completed.

## Findings

- `zone_offset` in C and in the interpreter differ for a fraction of a millisecond.
- A message of `panic` with a line break in it is cut there in C.
- `pixels::glass_looks_the_same` can hang in a browser, and then the whole job ends without a result.
- The language server offers no paths inside of the text of an `asset`.
- `every_color_of_the_library_is_known` in `mosaic_lsp` fails with `color.data_1`.
- The folder of a program in `crates/mosaic_tools` has only the name of the program, so two programs with one name build into the same place.
