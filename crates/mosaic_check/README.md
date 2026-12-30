# mosaic_check

Reads the syntax trees of a package, finds out what each name and each expression means, says what is wrong, and gives the program in the form that all later steps use ([mosaic_ir](../mosaic_ir)).

```rust
let project = mosaic_check::load(path).project;
let checked = mosaic_check::check(&project);
for diagnostic in &checked.diagnostics {
    print!("{}", mosaic_base::render::text(project.sources(), diagnostic, false));
}
```

`checked.program` is only complete if no diagnostic is an error. `checked.index` says for tools where each thing is declared and used. Editors ask `look`, which checks only the files that are visible, says what can stand at a place, and can be stopped.

## The way of a program

Each step needs only what the ones before it have found, and none goes back. `Checker::run` in `checker.rs` is the list.

| Step | What it knows afterwards | Where |
|---|---|---|
| Names | what each module declares, imports and exports | `collect`, `names`, `declarations` |
| Types | the type of each field, parameter, property and result, and which components show things in space instead of flat views | `types`, `signatures`, `traits`, `comps/kinds` |
| Templates and tokens | what a template can set, which groups of tokens there are | `templates`, `tokens`, `themes/uses` |
| Code | the type and the meaning of every expression, as IR | `body` |
| Views | which value of a property counts, and what each view updates for | `body/view`, `comps` |
| Apps | routes, windows, settings, tests, `explore` | `apps`, `body/test`, `body/view/render` |
| The whole program | effects, services that nobody provides, computed values that need themselves, themes with values that can't be read, code for graphics cards | `comps/rules`, `effects`, `circles`, `themes`, `shaders`, `kernels` |

### Which value counts

A property of a view can have a value from its call, from templates, from rules, from a theme and from the component itself. The checker decides as much as it can: a `Sheet` (`body/view/sheet.rs`) has at most one value that always holds for each property, and rules that can still win over it. So a running program never looks for templates, and an argument that is always there leaves nothing of what it hides. `tests/precedence.rs` has the algorithm of the specification in its simplest form, and compares both for programs made at random.

### Refinement types

`int where self >= 0 && self <= 256` is a type of its own. That a value has it is proved from what is known at the place: conditions around it, other types, what a loop counts (`refine`, `body/proof`). What can't be proved is an error that says what is missing, with an example that was computed (`refine/example`), so that it is always one that really happens.

### Code that is checked in several ways

The type of an expression can depend on what it is for: in `a ?? b`, `b` can be an optional or not, and `[.up, .down]` has the type of what is looked for in it. `Body::first_right` in `body/attempt.rs` checks an expression in one way after the other until there is no error. What a failed attempt has found is taken back, with its diagnostics, names and facts, and the last way stays with its errors. This only costs something in code with mistakes. Attempts inside of attempts could multiply, so altogether at most 64 times as much code is checked again as the outermost expression has.

## Speed

`cargo run --release -p mosaic_check --example speed -- 2100 4 5` makes a package with so many components, so many in a file, and measures so many rounds: checking everything, checking everything after a small change, and what an editor asks after each letter.

- Everything is checked again after a change, except for syntax trees, which files keep. `look` only checks code in the files that are visible, but the declarations of all.
- What is asked for each member of a component is found once for all of them: `comps/rules/order.rs` follows what each value needs in one pass, because a component can have hundreds of values that need each other.
- Where a component is followed into those that it shows, two ways lead to the next one as soon as it is in both branches of an `if`, and 40 such components are more ways than any computer can take. So what is found about a component is kept for the next question (`comps/rules/labels.rs`, `keys.rs`), or the number of steps is limited (`Steps` in `comps/rules/walk.rs`). `tests/large.rs` has programs of this kind.
- Types grow in the same way: `let b = (a, a)` has twice the parts of `a`. `Checker::ty` counts them, and one with more than 2000 is `type.too_large`. All other code can go through the parts of a type without a limit of its own.
- The solver for refinement types has a fixed number of steps, not a time limit, so that the same code is right on every machine.

## Diagnostics

A diagnostic is for somebody who doesn't know yet what the rule is.

- One mistake gives one error, at the place that has to change. After an error an expression has the type `Error`, which fits everywhere, so that nothing else is said about it.
- The message says what is there and what is needed, in words from the program. Notes say why, or what can be done instead.
- A fix is offered when it is clear what was meant, and it leads to a program without this error. `Certain` is for what `mosaic fix` may do by itself.
- Names from other languages are known: `hover` in a rule, `useState`, `.flex_start`, `string.length`. See `suggest` and `body/meant.rs`.
- Every code has an entry in `codes`, with an example that is wrong and one that is right. Both are checked by a test, and `mosaic explain` shows them.

Things that follow from an error elsewhere are left out in `finish.rs`: a name isn't unused if the code that would use it couldn't be read. `misfits.rs` leaves out what is wrong with the uses of a declaration whose type doesn't fit its value. What people from other languages write is in `suggest/`, and `body/meant.rs`, `body/unknown.rs`, `body/hidden.rs`, `body/called_on.rs` and `body/keys.rs` find what a name that nothing has stands for at its place. A name that doesn't exist hides more where it is declared, and the checker remembers that:

- `extend Nodee { … }`: its members are missing on the type that was meant (`Checker::homeless`).
- `extend Fish: Anmal` and `<T: Anmal>`: the type may have any trait and any member (`Checker::may_have_more`).
- `consume storge`: nothing is said about the service that is used without being consumed.
- `f(missing, x => x.id)`: a type parameter that only the wrong argument says is of the type `Error` for the other ones (`Body::unknown_after_mistake`).

## Tests

| Test | What it does |
|---|---|
| `golden` | the programs in `tests/cases`, with exactly the diagnostics that stand there. Every fix is applied, and has to help. Programs without errors go through all steps of the IR. `habits.txt` and `habits_in_tests.txt` have what people write who know other languages and frameworks |
| `lowered` | what becomes of components, as text |
| `spec` | every example and every error rule of the specification |
| `examples`, `documents` | everything in `examples`, the guide, the skills and what `mosaic new` starts with: nothing is said about it |
| `precedence` | which value counts, against the algorithm of the specification |
| `random` | programs that were changed at random: no panic, places that exist, fixes that don't break anything |
| `random_packages` | the same for packages that use each other |
| `large` | deep nesting, long chains, big literals and many components end in time and without a full stack |
| `index…`, `look` | what tools ask |
| `library`, `themes` | the library in `std` by itself, and its colors for every hue |

```sh
UPDATE=1 cargo test -p mosaic_check --test golden          # writes what was found; look at the changes
CASES=themes,style cargo test -p mosaic_check --test golden
ROUNDS=100000 SEED=7 cargo test -p mosaic_check --test random
LAST=folder cargo test -p mosaic_check --test random       # keeps what each thread is at, for a program that never ends
```
