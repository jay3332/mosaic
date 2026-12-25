# Mosaic for coding agents

One folder with everything that an agent needs for [Mosaic](https://github.com/jay3332/mosaic), in the form that the programs for agents
install by themselves. How to install it is on the page [For coding agents](../../site/pages/agents.md).

| What | For | Where |
|---|---|---|
| Three guides | all | `skills/`, copies of [`skills/`](../../skills) |
| Tools: `docs`, `outline`, `check`, `fix`, `tree`, `render` and more, from `mosaic mcp` | all | `.mcp.json`, `mcp.json` |
| Problems after each change, from `mosaic lsp` | Claude Code | `.lsp.json` |
| Problems after each change, from `mosaic check --edited` | Codex, Copilot | `com.openai/`, `com.github.copilot/` |

All but the guides need the command `mosaic`, which [`install.sh`](../../tools/install.sh) and [`install.ps1`](../../tools/install.ps1) install.

- Claude Code reads `.claude-plugin/plugin.json` here, and [`.claude-plugin/marketplace.json`](../../.claude-plugin/marketplace.json) at the top, which Codex and
  Copilot use as well.
- The others read `plugin.json`, in the format of [agent-plugins.org](https://agent-plugins.org). Its version 1.0.0 is the newest that all of them take.
- Cursor gets the same from [our extension for VS Code](../vscode), and Gemini CLI from `gemini-extension.json` at the top.

The guides have to be real copies: a plugin is installed without what lies beside it, and one of the programs leaves out links without a word.
After a change in `skills/`, run `python3 editors/agents/make.py`. A test in `mosaic_mcp` says when that was forgotten.

To try it without installing it: `claude --plugin-dir editors/agents`.
