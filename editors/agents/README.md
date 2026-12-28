# Mosaic for coding agents

One folder with everything that an agent needs for [Mosaic](https://github.com/jay3332/mosaic), in the form that the programs for agents
install by themselves. How to install it is on the page [For coding agents](../../site/pages/agents.md).

| What | For | Where |
|---|---|---|
| Three guides | all | `skills/`, copies of [`skills/`](../../skills) |
| Tools: `docs`, `outline`, `check`, `fix`, `tree`, `render` and more, from `mosaic mcp` | all | `.mcp.json` |
| Problems after each change, from `mosaic lsp` | Claude Code | `.lsp.json` |
| Problems after each change, from `mosaic check --edited` | Codex, Copilot | `hooks/` |

All but the guides need the command `mosaic`, which [`install.sh`](../../tools/install.sh) and [`install.ps1`](../../tools/install.ps1) install.

- Each program reads a description of its own: Claude Code `.claude-plugin/`, Codex `.codex-plugin/`, Copilot `.plugin/`. All three find this folder
  in [`.claude-plugin/marketplace.json`](../../.claude-plugin/marketplace.json) at the top.
- Cursor gets the same from [our extension for VS Code](../vscode), and Gemini CLI from `gemini-extension.json` at the top.
- **Don't add a `plugin.json` or a `hooks/hooks.json` here.** The first is the common format of [agent-plugins.org](https://agent-plugins.org), and wins over
  all of these. Programs then start the server in the folder of the plugin and not in the project. The second would check twice in Claude Code.
- The guides have to be real copies: a plugin is installed without what lies beside it, and one of the programs leaves out links without a word.
  After a change in `skills/`, run `python3 editors/agents/make.py`. A test in `mosaic_mcp` says when that was forgotten.

To try it without installing it: `claude --plugin-dir editors/agents`.
