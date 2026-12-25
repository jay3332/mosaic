# For coding agents

Mosaic is made for people and for the agents that work with them. An agent can't see a screen well, and it hasn't read a million programs in a new language. So Mosaic tells it what it needs, as text.

## Two commands

In Claude Code:

```text
/plugin marketplace add jay3332/mosaic
/plugin install mosaic@mosaic
```

In Codex:

```sh
codex plugin marketplace add jay3332/mosaic
codex plugin add mosaic@mosaic
```

Then ask for something: "Make a list of things to buy that stays after closing."

## Other programs

| Program | How it gets the same |
|---|---|
| VS Code, Cursor | Our extension brings it. Nothing has to be set up |
| Copilot CLI | `copilot plugin marketplace add jay3332/mosaic`, then `copilot plugin install mosaic@mosaic` |
| Gemini CLI | `gemini extensions install https://github.com/jay3332/mosaic` |
| opencode | `mosaic skills --install ~`, then `opencode mcp add mosaic --global -- mosaic mcp` |
| Zed | Our extension, and `mosaic skills --install ~`, which also adds the tools to its settings |

For any other program, `mosaic skills --install .` puts the guides into the project, where most agents look for them. The tools need these lines in the file where the program keeps its servers:

```json
{ "mcpServers": { "mosaic": { "command": "mosaic", "args": ["mcp"] } } }
```

## The command

All but the guides need `mosaic`. On Linux and macOS:

```sh
curl -fsSL https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/jay3332/mosaic/main/tools/install.ps1 | iex
```

It is one file in your own folder, and needs no administrator. There is no release yet. Until the first one appears, build it with `cargo build --release -p mosaic_cli`.

## What an agent gets

- **Three guides**: the language and its library, how to make something look good, and how to bring a program over from React, SwiftUI, Compose or Flutter. An agent reads a guide when a task needs it.
- **Tools**: `docs` finds a component by what it is for. `outline` shows what a project has in few words. `check` and `fix` name problems and correct those that are certain. `tree` shows a screen as text, with what people will have trouble with, and `render` as a picture.
- **Problems after each change** of a `.mos` file, without asking, where the program can do that.

The same is there as commands: `mosaic docs`, `mosaic check --json`, `mosaic tree` and so on. Mistakes that come from other languages, such as `useState` or `class`, are recognized, and the [message](/reference/messages/) says what it is called here.

## Give it this site

Every page here is also there as Markdown: put `.md` behind its address. [`llms.txt`](/llms.txt) lists all pages with a sentence about each.
