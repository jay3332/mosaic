# mosaic_fuzz

Writes random Mosaic programs, and compares the parts of Mosaic on them. Its sources are the specification in `spec/` and the declarations in `std/`; it knows nothing about how the checker and the interpreter work. So when it disagrees with one of them, the chapter decides who is right.

A seed gives the same program on every machine and in every build.

## Programs

| Kind | What it is | What is known about it |
|---|---|---|
| `pure` | Types, statements, expressions and the library, in one function that the component `App` calls | Every line that it prints and how it ends, from an evaluator that was written from the specification (`src/eval`) |
| `nested` | The same, and each has an optional of an optional, such as what `get` gives for a `Map<string, int?>`. No other kind has them, because mistakes with them would hide the rest | The same |
| `ui` | Components, services, contexts, tasks and a script of clicks, text, time and sizes in a `test` | The same, from a model of turns after `spec/model/turns.py` (`src/machine`). About a third has layout, themes, layers, focus, gestures or lazy lists that the model doesn't cover: these are only compared between backends |
| `mistakes` | A right program with one change that breaks one rule | The code of the diagnostic and the place where it must be reported, and that nothing else is reported |
| `changed` | Two forms of a program: other names, another order of declarations, a value with a name, `if` as `match`, a view in a component of its own, code that never runs, expressions that read nothing as constants | That both do the same |
| `grammar` | Texts from the productions of the chapters, also damaged | What the grammar says, as `spec/check_grammar.py` does |
| `facts` | Values that a condition has tested, something that changes them behind it, and a refinement type that asks for them (`src/facts`) | No value of a refinement type breaks its condition: the interpreter looks again at each one that the checker has proved (`Options::checks_proofs`). What the section "What is known" of chapter 4 promises is accepted |
| `givens` | Two components: one has a `spec` that says what a property is, as in `given a == "Play"`, and the other has that constant (`src/givens`) | That `mosaic prove` says the same about both |
| `unfinished` | Programs of the repository in which something is missing, is there twice or is another word (`src/unfinished`) | That everything that looks at a file while somebody writes it gives an answer, soon, and about places that exist |

Mistakes are made in two ways: from the tables `src/mistake/rules_*.txt`, in which `‹right¦wrong›` is the change, and by breaking the tree of a random program (`src/mistake/changes.rs`). One of the latter is a constant that stops only if an expression of the program is evaluated right while compiling. `src/mistake/codes.rs` lists the codes of appendix C that have no program, with the reason. A test fails if a code of the specification is in neither, and another if the checker doesn't find a change of the tables where it should. Changes with the word `open` behind their code are those that it doesn't find yet: `mosaic-fuzz rules` tries them all, and names those that it finds by now.

## Command

```sh
cargo run --profile fuzz -p mosaic_fuzz -- run pure --count 10000
cargo run --profile fuzz -p mosaic_fuzz -- show ui 42
cargo run --profile fuzz -p mosaic_fuzz -- shrink pure 42
```

Without arguments it lists everything. `run` ends with 0 if nothing was found; otherwise it lists each kind of finding once, with how often it came and the first seed. `--shrink` makes these programs small, and `--save folder` writes them as files for the corpus. `--size`, `--depth`, `--mixing` and `--stops` say how large programs are and how much is in them; `--only` and `--without` choose features, whose names are in `make::Features`.

`hunt` does the same as `run` with as many processes as the machine has cores, for hours. A program can end its process, by asking for all memory for example; then the programs of that process are looked at again in halves until one is left. Each new kind of finding is told at once, and every minute how many programs there were since the last one:

```sh
cargo run --profile fuzz -p mosaic_fuzz -- hunt ui --from 1000000 --count 1000000 --memory 6
```

A mistake that random programs come upon all the time hides others. Until it is corrected, its feature can be left out with `--without`. What is known to be wrong is in `corpus/open`.

`shrink` works on the tree of the program and finds out anew what each smaller one must print, so the result is a right program with a right expectation. `reduce file command` does it for any text and any command.

`fits path` asks the prover of each component of a package or a file whether everything in it fits, as the test `everything_in_the_library_fits` of `mosaic_prove` does, and says how long that took and what stands in the way. With a name behind the path it is about the components that have it in theirs, also those of the library with the types that the program uses. `--steps` lets it try harder.

## Unfinished programs

People write unfinished programs all day, and the server for editors checks each of them. `unfinished` takes the examples, the cases of the checker and other programs of the repository, or those in the paths behind it:

```sh
cargo run --profile fuzz -p mosaic_fuzz -- hunt unfinished --count 1000000 --chunk 2000
cargo run --profile fuzz -p mosaic_fuzz -- run unfinished examples --count 5000 --parts together
cargo run --profile fuzz -p mosaic_fuzz -- shrink unfinished 42
```

It has parts of its own. `together` checks 32 as modules of one package, which is by far the fastest, `format` formats a text, `check` checks it alone, makes the fixes that are offered and checks that, and `editor` types it into the server, and asks for everything that an editor can at a few places. A finding is a panic, a place that isn't there, or a check that takes more than 5 seconds, or `--within`. What doesn't end at all ends the process: use `hunt`, which goes on.

A panic is told with its place in the source of Mosaic. One that comes only if some programs are checked together is told with the smallest group for which it does (`src/caught.rs`). A build with `panic = "abort"`, as that for releases, can't catch any: it says the place and ends, and `hunt` finds out which program it was.

## Refinement types

```sh
cargo test -p mosaic_fuzz --test facts                                          # a thousand programs, what is open, and what must stay accepted
cargo run --profile quick -p mosaic_fuzz -- run facts --count 20000 --shrink    # more programs, and a small one for each kind of mistake
cargo run --profile quick -p mosaic_fuzz -- show facts 42                       # one program, with what is known about each value in it
```

A finding is named after the ways in which the program has changed the value (`Ways` in `src/facts/mod.rs`), such as `wrong value: conditions`. `--only` and `--without` choose them. `tests/facts/open.txt` lists what the checker still gets wrong, and `tests/facts/refused.txt` right programs that it doesn't take yet. Whoever corrects one takes it out there.

## Parts

`--parts a,b` says what programs are compared with. Without it, these five are used:

| Part | What it does |
|---|---|
| `syntax` | Parses the text and formats it; both must keep its meaning |
| `check` | The checker accepts it without a warning, and the IR is valid |
| `interp` | The interpreter runs the test, as the program is |
| `opt` | The same for the optimizer in every level. `opt-dev`, `opt-speed` and `opt-size` are one level alone |
| `window` | The component runs in a window that gets clicks, keys and time as a shell gives them, as it is and in every level (`window-opt-dev`, …). Trees must be the same too |

These need the features `js` and `c` of the crate, and run only when they are named, because compilers take their time:

| Part | What it does |
|---|---|
| `js`, `js-dev` | JavaScript of a release and for development, in Node |
| `js-apart` | A release in which every program runs as a work in the background, in a thread that stands in for a web worker. Those that need the page are left out |
| `page`, `page-dev` | The same for programs with an interface: a page of a release and for development, whose test clicks and types in a small stand-in for a browser |
| `page-chromium` | The same release in Chromium. Node has to find Playwright: `NODE_PATH=…/node_modules` |
| `c` | C of a release, built by clang with checks of memory and of what C leaves undefined; blocks that nobody frees are found too |
| `c-gcc`, `c-dev`, `c-apart` | C of a release by GCC, C for development by clang, and a release in which the program runs as a work in the background, on a thread of its own |

Most `pure` programs have a service that counts. The parts for C can't run one alone, and with one no program can leave the page for `js-apart`: they leave such programs out. With `--without counting,services` they run all. The last lines say how many programs each part has really run.

The program for `c` is the core of the runtime with the stand-ins of its own tests for a screen, and with one for texts in English (`compare/english.c`): the part of the runtime that is written in Rust isn't needed.

All but `page` run programs without an interface. The generators can say what they can't make yet: such a program is left out and not a finding.

`page` compares what a program does: what it prints, the texts in it, what a screen reader is told, and how it stops. The stand-in is `crates/mosaic_js/runtime/dom`. It doesn't lay out, so the programs of such a run never print where something is and how large, and are others than without `page`. How a page looks is a question for the tests in a real browser.

```sh
cargo run --profile fuzz -p mosaic_fuzz --features js,c -- run pure --count 10000 --parts interp,js,c
cargo run --profile fuzz -p mosaic_fuzz --features js -- run ui --count 1000 --parts interp,page
```

## Adding a backend

A backend is one function: a program with its script in, printed lines and trees out.

```rust
pub trait Backend {
    fn name(&self) -> &str;
    fn run(&mut self, job: &Job) -> Outcome;
}
```

A backend that needs the checked program, or starts a compiler that is better started once for many, returns `true` from `wants_checked` and has `run_checked`, which gets up to 32 programs that were checked together: `Accepted::program` is the IR of all of them, `Accepted::levels` has it optimized, and `Accepted::file` says which functions are whose. It gives `None` for a program that it can't run yet. `compare/js.rs`, `compare/page.rs` and `compare/c.rs` do this with `compare/batch.rs`, which builds one program of all functions, looks for the one that breaks a build, and goes on after one that ends the process.

- `Job::source` is the only file of the program. Its last item is a `test` that shows the component `Job::app`, does the steps and prints what matters. `Job::script` has the same steps as data, for a backend that can't run tests. `Job::main` is the function that does everything in a `pure` program, for a backend that can't show components.
- `Outcome::lines` are the texts given to `print`, in order.
- `Outcome::trees` is what is on the screen after each step, or empty. Two backends that give trees must give the same ones; `compare::tree` writes them.
- `Outcome::end` is `Fine`, `Stop` with a code of appendix E, `TooLong`, which is compared with nothing, or `Broken` if the backend itself failed.

In a test of the crate of the backend:

```rust
let mut parts = Parts::default().with(MyBackend::default());
let cases: Vec<Case> = (0..200).map(|seed| make::pure(seed, Settings::default())).collect();
for (case, found) in cases.iter().zip(parts.compare(&cases)) {
    if let Some(finding) = found.first() {
        let small = parts.shrink(case.clone(), &finding.kind);
        panic!("{}\n{}\n{}", finding.kind, finding.detail, small.source());
    }
}
```

A backend is compared with what is known about the program, and with the interpreter if nothing is.

`compare::interp::Interpreter` shows both ways to run a program. `run_program` runs its test. `show_program` opens the component in a window and does the steps of `Job::script` there with clicks, keys and time, as a shell gives them, and so has trees too; `compare/window.rs` says what a step means for a window. For a program that somebody wrote, `Job::of_file` reads the steps from its test.

A backend can also be a command, with `--backend js='node run.mjs'`. It gets the path of the program as its last argument, runs the test in it, and writes to its output

```text
prints "1"
prints "two\nlines"
tree "Button \"Save\" at 0,0 80x32\n"
stops with int.overflow
```

The last line is `ends`, `stops with` and a code, `takes too long`, or `breaks "why"`. `compare::report` reads and writes this.

## Corpus

`corpus/` has programs that once showed a mistake, with what is right in comments at the end; a test runs them all. `corpus/open/` has those that still do, each with the rule of the specification. `mosaic-fuzz corpus crates/mosaic_fuzz/corpus/open` shows which are right by now: these move to `corpus/`. Without `--parts`, only the five parts are asked, so files whose names begin with `c_` or `js_` need `--parts interp,c` or `--parts interp,js`.

## Features of the crate

`syntax`, `check`, `interp`, `prove` and `editor` each bring in a part of Mosaic to compare, and all are on by default. `js` and `c` add the generators; the tests of the crate then compare those too, and need Node, clang and GCC. Writing programs, predicting them and running commands with `--backend` needs none of them.
