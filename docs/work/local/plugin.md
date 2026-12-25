# Mosaic for coding agents in one step
Status: working
Updated: 2026-12-25 09:29 UTC
Paths: editors/agents, .claude-plugin, gemini-extension.json, editors/vscode where it starts the server, crates/mosaic_mcp, crates/mosaic_cli, .github/workflows/tool.yml, tools/install.*, site/pages/agents.md

## Done
1. **One folder**, `editors/agents`, with the three guides, the server of tools and the problems after each change. `make.py` copies the guides, and a test says when that was forgotten.
2. **Seven programs**: three install the folder with two commands, one takes the file at the top, VS Code and its relatives get it from our extension. For the last two, `mosaic skills --install` writes what they need, and asks before it changes a file. New: `mosaic check --edited`, which a program calls after each change.
3. **The command**: `Tool` with `systems=all` builds it for five systems with checksums. `install.sh` and `install.ps1` take the newest one, check it, and say what they do. There is no release, so without one they say how to get the command.
4. **Tried**, see below. Because of it, `mosaic docs references/state.md` shows the files of the guides, and the guide has an example that keeps a list, with its test.
5. `site/pages/agents.md` begins with the two commands.

Corrected on the way, each in a commit of its own:
- Many `_` in a row took time that grows with the square of their number, since `5c5669ed`. That was `repeated_pieces`, which failed now and then.
- Ctrl+Z gave the terminal back for a moment where no shell could continue the program, and Ctrl+C ended it then. That was `everything::every_example_runs`.
- `gallery::sizes` compared two moments of a spinner.

## How it was tested
RUNS

An agent in an empty folder got "make a list of things to buy that stays after closing", once each:

| | Without | With | With, after the corrections |
| --- | --- | --- | --- |
| Steps | 30 | 28 | 21 |
| Time | 53 s | 58 s | 43 s |
| Cost | $0.255 | $0.246 | $0.226 |
| Mistakes that `check` found | 4 | 2 | 1 |
| Things it asked for and didn't get | 6 | 9 | 4 |

One try each says little about time and cost. All three programs pass `check` and their own tests, and I started each twice: the list is still there. What it asked for: files of the guides outside of its folder, and a script to start the program twice.

Installed with the two commands in one of the programs, in settings of its own. **Not tried, only written by today's documentation**: the other six, which aren't on this machine.

## Questions
1. Jay wants no names of tools for agents in commits, code and documents, and this task needs them in names of files, on the page and in the folder's README. I left them there, and nowhere else. Is that right?

## For others
- `whole`: the three corrections above were "to be looked at" or without an owner.
- When the first release is there, the page needs one sentence less, and `install.sh` works as it is.
