# The small machine

For an agent on a small server: 2 virtual cores, 4 GB of memory of which about 1.4 GB are free, Debian 12, no graphics card. Read [`README.md`](README.md) first: branches, reports and commits work as they do for everybody. This file has what is different here, and the tasks.

**Tokens don't have to be saved here**, unlike on most other machines. So this machine does what takes much thinking and writing and hardly any computer: it writes code that GitHub compiles, reads what nobody else has read a second time, and tries Mosaic as somebody who sees it for the first time.

## Rules for this computer

It has other work to do, which must not notice any of this.

1. **Nothing is compiled here** that is larger than a small crate. `mosaic_check` alone takes 1.3 GB, which is all that is free. If memory runs out, the system ends programs, and those could be the ones that this computer is there for.
2. Put [`ci/small.sh`](../../ci/small.sh) before everything that does more than read or write a file. It runs one command at a time, after everything else, and lets the system end it first.
3. `ci/small.sh mosaic check` is fine: it takes 50 MB and less than a second. So are `rustfmt`, `git`, `node` for small scripts, and `NEED=1000 LIMIT=1200 ci/small.sh cargo check -j 1 -p <crate>` for `mosaic_base`, `mosaic_abi`, `mosaic_syntax`, `mosaic_solver`, `mosaic_locale` and `mosaic_layout`. No browser, no `rust-analyzer`, no other crate.
4. **At most three agents at once**, and fewer while less than 500 MB are free (`free -m`).
5. No administrator's rights, also if you have them: no packages of the system, no updates, no restart, no services, no swap, no firewall. Never stop, slow down or look into other programs, and don't read files outside of your own folder.
6. Everything of yours is in one folder, `~/mosaic-work`, below 10 GB: the clone (`git clone --filter=blob:none`), a worktree for each task, the toolchain, downloads.
7. The computer has an address on the internet. Whatever listens does so on `127.0.0.1`, and only while you need it.
8. The repository is public. The processor, the memory and "Debian 12" may be in a report. The version of the kernel, how long the computer has been running, what else runs there, its provider, name and address may not.

## How GitHub compiles for you

**The command `mosaic`** comes as a file from the workflow [`Tool`](../../.github/workflows/tool.yml), made in Debian 12:

```sh
gh run list --workflow tool.yml --status success --limit 3
gh run download <number> -n mosaic-linux-x64 -D ~/mosaic-work/bin && chmod +x ~/mosaic-work/bin/mosaic
```

Beside it is `commit.txt`, which says what it was made from. It is made for each push to the shared branch that changes code. For another state, merge that into the branch `local/tool` and push it, or start the workflow by hand: `gh workflow run tool.yml --ref local/<task>`.

**Tests** come from the workflow [`Try`](../../.github/workflows/try.yml), which tests, formats and lints the crates that you name:

```sh
git commit -m "Close a database when its handle goes [test mosaic_c mosaic_check]" && git push
until [ "$(gh run view <number> --json status -q .status)" = completed ]; do sleep 60; done    # in the background
gh run view <number> --log-failed | tail -60
```

As soon as it is on `main`, this is better, because nothing else runs beside it: write `[skip ci]` into the message, then `gh workflow run try.yml --ref local/<task> -f crates='mosaic_c mosaic_check'`, with `-f system=windows-latest` or `macos-latest` if it depends on the system. `mosaic_shell` has [a workflow of its own](../../.github/workflows/shell.yml) with windows, phones and tablets, which starts by hand too. Ask it for a part: `gh workflow run shell.yml --ref local/<task> -f part=linux`, or `apple` (macOS, iPhone and iPad), `windows`, `phones` (Android; one of them with `-f phone=36`) and `mosaic run`. Without a part, everything runs.

- Only 20 jobs run at a time for all machines, so ask for the crates that you changed, not for all.
- A round takes from one minute for a small crate to 15 for the checker and the generators. So work on two or three branches in turns, and never wait for one.
- **Whoever writes code gets it to work, too.** `ready` means that a run for the newest commit has passed, with its number in the report. Code that others have to correct costs them more than it saves.
- You see an error only a round later. So read the signatures that you use instead of guessing them, write in steps of a few hundred lines, and let another agent read each step as a compiler would before you push it.

## Before the first task

The report `docs/work/local/machine-9.md` on the branch `local/machine-9`: what the machine has, within rule 8, and whether `mosaic check` runs with the file from GitHub.

## The tasks

Three kinds at the same time: one agent writes code, one reads, one tries. Within a kind, in this order. A branch that is there already means that somebody has the task: then take the next one.

### Writing

**`test-command`**: `mosaic test`, which the list for 26 December needs and which isn't on any branch. `mosaic_interp::tools::test_run` runs tests already. What is missing is the command, as [`tools.md`](../design/tools.md) and [chapter 19](../../spec/src/chapters/19-tests.typ) describe it: a path and a filter, what a failed test shows and where, `--json`, `--watch`, the exit codes, tests of the terminal such as in `crates/mosaic_cli/tests/program`. `run` and `check` in `mosaic_cli` show the form. Try it with every program in `examples`. Then `mosaic prove`, in the same way, on `mosaic_prove`. Look at the board before you begin: the cloud works on this command too, and may have it.

**`system-look`** is small, and only GitHub's machines can test it anyway. `accent` and `text_scale` of `mosaic_shell`'s `Appearance` on Windows, Android, macOS and iOS. Each place has a `TODO` that says where the value comes from; `local/desktops-2` does the same for Linux and shows the form. Jay has decided: programs hear of both, nothing changes by itself, and a program that doesn't use them pays nothing. Paths: `crates/mosaic_shell/src/{apple,windows,android}`.

**[`foreign`](board.md#foreign)**: C, second round. Begin with entry 118, a mistake that can be corrected right away. Sections 13 and 14 of [`cores.md`](../design/cores.md) answer what a design was to find out, and step 4 there is what to build: chapter 18, the declarations, `crates/mosaic_c/src/code/externs`. `mosaic bind` on `local/bind` writes such declarations out of headers; what it can't say yet is in its report. The eighth machine has this for later, so ask on the branch `local/foreign` by taking it.

**`insight`**, as soon as `seeing` is joined: `mosaic diff`, `why`, `explore` and `bench`, as [`tools.md`](../design/tools.md) describes them, in this order. `diff` first: what changed for the eye between two states of a project, as words and as pictures. Each is a part in `mosaic_tools` with a command in `mosaic_cli`. One branch for each command, so that each is joined when it works.

### Reading

**`review`**: other machines save tokens, so most of what was joined since the evening of 24 December has been read by its author only. Read it branch by branch, as it stands in the shared branch.

- Two agents for each branch who don't know of each other: one asks whether it does what its design says, the other looks for what breaks it: empty, enormous, at the same time, stopped in the middle, in another language, with a foreign file.
- A third tries to refute each finding. What is left has the smallest program or test that shows it. No remarks about taste.
- Begin with `background`, `moments`, `core-2`, `corrections-2`, `language-2`, `same-release`, `effects`. Then whatever is `ready` on the board and not joined yet, because a mistake that is found before joining costs least.
- Corrections of up to 20 lines go on `local/review`, with a test, `ready` every two hours. For larger ones one line each under *For others*, by crate, the worst first, and nothing that isn't certain: what others read costs them tokens.

**`look-<crate>`**: [`second-look`](board.md#second-look) for the crates that nobody has had yet. First those that take what strangers send or have `unsafe` in them: `mosaic_media`, `mosaic_rt`, `mosaic_mcp`, `mosaic_solver`, `mosaic_shell`, then `mosaic_lsp`, `mosaic_tui`, `mosaic_interp`. The graphics crates belong to the eighth machine, and `mosaic_package`, `mosaic_syntax`, `mosaic_text`, `mosaic_layout`, `mosaic_image` and `mosaic_bundle` are done. One branch for each crate, and [`look-package.md`](local/look-package.md) shows how such a report looks.

### Trying

**`newcomer`**: point 5 of [the list for 26 December](board.md#by-the-end-of-26-december). Somebody hears of Mosaic today. Do they get to a program that works?

- Agents who may only use what a newcomer has: the command `mosaic`, `mosaic help`, `mosaic docs`, the guide, the site and the skills. They work in a folder without the repository and are told nothing else. If one looks into the source of Mosaic, its result doesn't count.
- Each writes one program, twelve in all: a list with saving, a timer, a form with checks, a table of 1,000 rows with a filter, a chat, the weather from a server, a small game, a tool for a terminal, a drawing, an app with five screens, an app in two languages, a component with tests and specs (as soon as `mosaic test` is there).
- Count for each: how often `mosaic check` until there were no errors, which messages led into a wrong direction, what was looked for in `mosaic docs` and not found, what was written as in another language and doesn't exist here.
- What happened to two of them is a mistake of ours. Correct the guide, the skill, what `mosaic docs` finds, or the message, whichever helps most. Look first whether `local/agents-2` or `local/messages-4` have it already.
- Then again, with new agents and the same tasks. The table of before and after is the result.

**`claims`**: everything that our documents say is true. Each README, the guide, the site and `architecture.md`, sentence by sentence against the code: names, options, numbers, what works on which system, links. Correct the document where the code is right. The other way round is a finding. Also what must not be in a public repository, in all branches: private data, keys, names of people and computers, code without its license.

## If nothing is left

`review` goes on as long as something is joined. Otherwise look at the board, take what nobody has begun and GitHub can compile, and write into the report what you would do next.
