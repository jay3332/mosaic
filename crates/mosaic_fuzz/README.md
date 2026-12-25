# mosaic_fuzz

Writes random Mosaic programs, and compares the parts of Mosaic on them. Its sources are the specification in `spec/` and the declarations in `std/`; it knows nothing about how the checker and the interpreter work. So when it disagrees with one of them, the chapter decides who is right.

A seed gives the same program on every machine and in every build.

## Programs

| Kind | What it is | What is known about it |
|---|---|---|
| `pure` | Types, statements, expressions and the library, in one function that the component `App` calls | Every line that it prints and how it ends, from an evaluator that was written from the specification (`src/eval`) |
| `ui` | Components, services, contexts, tasks and a script of clicks, text, time and sizes in a `test` | The same, from a model of turns after `spec/model/turns.py` (`src/machine`). About a third has layout, themes, layers, focus, gestures or lazy lists that the model doesn't cover: these are only compared between backends |
| `mistakes` | A right program with one change that breaks one rule | The code of the diagnostic and the place where it must be reported, and that nothing else is reported |
| `changed` | Two forms of a program: other names, another order of declarations, a value with a name, `if` as `match`, a view in a component of its own, code that never runs | That both do the same |
| `grammar` | Texts from the productions of the chapters, also damaged | What the grammar says, as `spec/check_grammar.py` does |

Mistakes are made in two ways: from the tables `src/mistake/rules_*.txt`, in which `‹right¦wrong›` is the change, and by breaking the tree of a random program (`src/mistake/changes.rs`). `src/mistake/codes.rs` lists the codes of appendix C that have no program, with the reason. A test fails if a code of the specification is in neither, and another if the checker doesn't find a change of the tables where it should. Changes with the word `open` behind their code are those that it doesn't find yet: `mosaic-fuzz rules` tries them all, and names those that it finds by now.

## Command

```sh
cargo run --release -p mosaic_fuzz -- run pure --count 10000
cargo run --release -p mosaic_fuzz -- show ui 42
cargo run --release -p mosaic_fuzz -- shrink pure 42
```

Without arguments it lists everything. `run` ends with 0 if nothing was found; otherwise it lists each kind of finding once, with how often it came and the first seed. `--shrink` makes these programs small, and `--save folder` writes them as files for the corpus. `--size`, `--depth`, `--mixing` and `--stops` say how large programs are and how much is in them; `--only` and `--without` choose features, whose names are in `make::Features`.

`shrink` works on the tree of the program and finds out anew what each smaller one must print, so the result is a right program with a right expectation. `reduce file command` does it for any text and any command.

## Adding a backend

A backend is one function: a program with its script in, printed lines and trees out.

```rust
pub trait Backend {
    fn name(&self) -> &str;
    fn run(&mut self, job: &Job) -> Outcome;
}
```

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

`corpus/` has programs that once showed a mistake, with what is right in comments at the end; a test runs them all. `corpus/open/` has those that still do, each with the rule of the specification. `mosaic-fuzz corpus crates/mosaic_fuzz/corpus/open` shows which are right by now: these move to `corpus/`.

## Features of the crate

`syntax`, `check` and `interp` each bring in a part of Mosaic to compare, and all are on by default. Writing programs, predicting them and running commands with `--backend` needs none of them.
