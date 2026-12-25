# Mosaic for Visual Studio Code

[Mosaic](https://github.com/jay3332/mosaic) is a language for user interfaces. Files end in `.mos`.

- **Colors** for the whole language, also in Markdown code blocks marked `mosaic`.
- **Snippets**: `component`, `state`, `match load`, `for`, `template`, `theme`, `test` and more.
- **While you type**, with the `mosaic` program: problems and fixes, completion, hover, definitions, references, renaming and formatting.
- **Preview**: *Mosaic: Open Preview* (`Ctrl+K V`, or `Cmd+K V` on a Mac) shows the file beside the editor.
- **Agents**: the agent in the editor gets the guides about Mosaic, and tools to look things up, to check, and to see a component as text or as a picture. Nothing has to be set up.
- **Tasks**: *Terminal: Run Task* offers `mosaic: check` and `mosaic: test`, and lists what they find under *Problems*.

## The mosaic program

All but colors, snippets and the guides need `mosaic`. The extension looks for it in `PATH` and where it is usually installed. If it is somewhere else, set `mosaic.path`:

```json
{ "mosaic.path": "~/mosaic/target/release/mosaic" }
```

After installing or updating it, run *Mosaic: Restart Language Server*. *Mosaic: Show Output* tells what the server says.

## Settings

| Setting | Default | |
|---|---|---|
| `mosaic.path` | `mosaic` | The program: a name in `PATH`, or a path. `~` and `${workspaceFolder}` work |
| `mosaic.server.enabled` | `true` | Whether to run the language server |
| `mosaic.agents.enabled` | `true` | Whether the agent in the editor gets the tools of `mosaic mcp` |
| `mosaic.trace.server` | `messages` | How much is written to the output while its log level is *Trace* |

A folder that you haven't [trusted](https://code.visualstudio.com/docs/editor/workspace-trust) can't change `mosaic.path`.

## Your own tasks

The problem matcher `$mosaic` reads the output of `mosaic check`, `test`, `build` and `fmt --check`:

```json
{
  "type": "mosaic",
  "command": "check",
  "arguments": ["--strict"],
  "problemMatcher": "$mosaic"
}
```

## Working on the extension

```sh
npm install        # in editors/, which holds the packages of all editors
cd vscode
npm run watch      # then press F5
npm test
npm run package    # makes a .vsix
```

The colors come from `editors/textmate` and the guides from `skills/`, and the build copies them here.
