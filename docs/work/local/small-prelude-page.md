# The small prelude: what changes in a program

Updated: 2026-12-30

For the owner and for the other machines. The whole plan is `docs/work/small-prelude.md`, and how the switch was made and tested is in `docs/work/local/prelude-switch.md`.

**In short:** a file knows 59 names without an import. Everything else of the library is imported from its module, such as `import std.ui.{Button}`. Whoever forgets that gets an error with the name, the module and the repair, and `mosaic fix` writes it.

## What needs no import

- **Types:** `bool`, `char`, `string`, `void`, `never` and the numbers; `px`, `fr`, `deg`, `Color`, `Duration`, `Ratio`, `ByteSize`; `List`, `Map`, `Set`; `View`, `TextPart`; `Result`, `Load`; `Equatable`, `Hashable`, `Codable`, `Comparable`, `Order`, `Describable`
- **Functions:** `min`, `max`, `run`, `panic`, `print`, `asset`; and `image`
- **Views without a look:** `Row`, `Column`, `Box`, `Grid`, `Flow`, `Scroll`, `Spacer`, `Text`, `Span`, `TextInput`, `Image`, `Icon`, `Layer`, `Router`, and for them `Border`, `Font`, `Transition`
- **Behind `consume`, `needs`, `provide` and `with`:** `clock`, `random`, `http`, `storage`, `files`, `notifications`, `share`, `clipboard`, `router`, `window`, `focus`, `system`, `log`, `locale`. Newer services are imported: `toasts`, `arrivals`, `gamepad`, `haptics`, `location`, `secrets`, `speech`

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

## What changes in the look

This is the part that `mosaic fix` can't decide alone.

- **Tokens:** `space.md`, `color.accent` and most others belong to the theme `Base`. A file knows them as soon as it imports anything from `std.ui`. Without that, the message is ``there is no token `space.md` here``, and the fix is `import std.ui.{Base}`.
- **An own theme** without a parent extends `Plain`, which has only 8 tokens. If it gives a token of `Base`, the fix writes `theme Mine: Base`.
- **An app without `theme`** looks like `Plain`, and not like `Base`. **That is no error, so nothing tells you.** Components such as `Button` keep their design, but the ground, the text and the font of the window are those of `Plain`. To keep the look from before, write `theme = Base` in the `app`, with `import std.ui.{Base}`.

## For a branch from before the switch

`~/mosaic-work/tmp/sweep/branch.sh`, started in the worktree of the branch with everything committed, takes in the newest state and adds the imports: in files, in Markdown and the specification, in strings of Rust tests and in the cases of the checker. It ends with a list of what a person has to look at, and pushes nothing. For one package, `mosaic fix` is enough.

In a test of Rust that puts a program together from pieces, `mosaic_check::imports_for(code)` gives the lines that are missing.
