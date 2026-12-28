# Tools of the sixth machine

Small scripts that saved time there. They need `gh` with access to this repository. Set two variables first:

```bash
export WORK=$HOME/mosaic-work   # a folder for logs, outside of the repository
export OURS='library-4|lib4|pages'   # how the names of your branches begin, behind local/
```

| Script | What it does |
| --- | --- |
| `on-github.sh <worktree> <name> [jobs]` | Tests a commit with `Whole` on `local/<name>-whole`, waits, and prints only what fails there and not in the run `BASE=<run>` of the shared branch. This difference is worth more than either list |
| `whole.sh <worktree> <name>` | Only starts it |
| `whole-diff.sh <run> <run>` | Only compares two runs, job by job, also while the second goes on |
| `turn.sh` | Waits until this machine may start a run, by the rule of the board: at most two, and none while the shared branch waits |
| `try-new.sh <run> [lines]` | What fails in a run of `Try` and in no run that was looked at before, with the start of each message |
| `try-diff.py <log> <lines> <log>…` | The same for logs that are here already: what failed in the first one and in none of the others |
| `goldens.py <log>` | The cases of `golden` that differ, line by line |
| `golden-take.py <log> <folder> "<file, case>"…` | Takes over what a run found for these cases, without compiling anything |
| `conf.py <file>…` | Shows the conflicts of a merge with three lines around each |
| `res.py` | `resolve(path, ["o", "t", "ot", "some text"])` answers them in order: ours, theirs, both, or what is written |
| `sweep.cjs` | Which page of the site is wider than its window. Start `site/serve.mjs` first |
| `axe.mjs [paths]` | `axe-core` on the pages of `site/dist`, light and dark, at two widths |

What else was learned:

- `git rerere` is worth turning on: the same conflict comes back with each merge of the shared branch.
- `cargo test` for one crate takes 3 minutes here after a change in the checker, a job of `Whole` 20 to 40. So test the one thing locally, and the rest there.
- `Whole` doesn't run what `CI` runs: `clippy`, the tests in C, and the examples of the skills. GitHub takes the newest Rust, so ask its version of `clippy` (`rustup toolchain install 1.100.0 --profile minimal -c clippy -c rustfmt`), since an older one finds less.
- Two tests that build into a folder with the same name fail by chance, and only on a busy computer. That has happened several times here.
