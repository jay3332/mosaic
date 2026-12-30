# The small prelude: what changes in a program

Updated: 2026-12-30 17:10 UTC

For the owner and for the other machines. The whole plan is `docs/work/small-prelude.md`, and how the switch was made and tested is in `docs/work/local/prelude-switch.md`.

**In short:** a file knows 59 names without an import. Everything else of the library is imported from its module, such as `import std.ui.{Button}`. Whoever forgets that gets an error with the name, the module and the repair, and `mosaic fix` writes it.

## What needs no import

- **Types:** `bool`, `char`, `string`, `void`, `never` and the numbers; `px`, `fr`, `deg`, `Color`, `Duration`, `Ratio`, `ByteSize`; `List`, `Map`, `Set`; `View`, `TextPart`; `Result`, `Load`; `Equatable`, `Hashable`, `Codable`, `Comparable`, `Order`, `Describable`
- **Functions:** `min`, `max`, `run`, `panic`, `print`, `asset`; and `image`
- **Views without a look:** `Row`, `Column`, `Box`, `Grid`, `Flow`, `Scroll`, `Spacer`, `Text`, `Span`, `TextInput`, `Image`, `Icon`, `Layer`, `Router`, and for them `Border`, `Font`, `Transition`
- **Behind `consume`, `needs`, `provide` and `with`:** `clock`, `random`, `http`, `storage`, `files`, `notifications`, `share`, `clipboard`, `router`, `window`, `focus`, `system`, `log`, `locale`. Newer services are imported: `toasts`, `arrivals`, `gamepad`, `haptics`, `location`, `secrets`, `socket`, `speech`, and `sounds`, `player`, `microphone` and `camera` of `std.media`

Members, names behind a dot such as `.center`, and templates of an imported component (`use Primary`) need no import either. What a program declares itself wins over a name of the library.

## When an import is missing

```
error[name.unknown]: there is no name `Button` here
 --> shop.mos:5:5
5 |     Button("Add", on click => count = clamp(count + 1, 0, 9))
  |     ^^^^^^
  = the module `std.ui` exports it
fix: import it from `std.ui`
1 + import std.ui.{Button}
```

`mosaic fix shop.mos` repairs it, and `mosaic fix` a whole package:

```
fixed shop.mos:5:5 import it from `std.ui` (name.unknown)
fixed shop.mos:5:39 import it from `std.num` (name.unknown)
2 problems fixed in 1 file
```

The editor offers the same, and writes the import when a name is completed. `mosaic docs Button` begins with the line to import, and `mosaic docs std.ui` lists a module. If two modules have a name, or one of the program has it too, the message names them all, and a person chooses.

An import that nothing uses is a warning, and `mosaic fix` takes it out.

## Tokens and themes

- **Tokens** such as `space.md` and `color.accent` belong to the theme `Base`. A file knows them as soon as it imports anything from `std.ui`, or if the package has a theme of its own that extends `Base`. Otherwise the message is ``there is no token `space.md` here``, and the fix imports `Base`.
- **A theme of your own** without a parent extends `Plain`, which has only 8 tokens: ground, text, focus ring, font, three motions, and light or dark. If such a theme gives a value to a token of `Base`, the fix writes `theme Mine: Base`.
- **An app without `theme`** has `Plain` now and not `Base`. It looks the same: the 8 tokens have the same values in both, and a component of the library takes all others from `Base`. A page with a `Button` and a `TextInput` was built with and without `theme = Base`, and came out the same byte for byte.

## For a branch from before the switch

`~/mosaic-work/tmp/sweep/branch.sh`, started in the worktree of the branch with everything committed, takes in the newest state and adds the imports: in files, in Markdown and the specification, in strings of Rust tests and in the cases of the checker. It ends with a list of what a person has to look at, and pushes nothing. For one package, `mosaic fix` is enough.

**When `high-contrast` follows**, `Plain` gets `look.high_contrast` as its ninth token, in `std/core/style.mos`, and `Base` no longer declares it. A theme on `Plain` has to be able to answer this wish of the system, and a component that reads the token mustn't fail there. It is `false` unless the system sets it, as in `Base`, and a program that doesn't read it gets no byte for it. The places that say 8 tokens change with it: this page, `docs/work/small-prelude.md`, chapter 10 of the specification, and the code and tests that name the tokens of `Plain`.

In a test of Rust that puts a program together from pieces, `mosaic_check::imports_for(code)` gives the lines that are missing.
