# Mosaic for Visual Studio Code

[Mosaic](https://github.com/jay3332/mosaic) is a language for user interfaces. Files end in `.mos`.

- **Colors** for the whole language, also in Markdown code blocks marked `mosaic`.
- **Snippets**: `component`, `state`, `match load`, `for`, `template`, `theme`, `test` and more.
- **While you type**, with the `mosaic` program: problems and fixes, completion, hover, definitions, references, renaming and formatting.
- **Preview**: *Mosaic: Open Preview* (`Ctrl+K V`, or `Cmd+K V` on a Mac) shows the file beside the editor.
- **Tasks**: *Terminal: Run Task* offers `mosaic: check` and `mosaic: test`, and lists what they find under *Problems*.

## The mosaic program

The last three need `mosaic`. The extension looks for it in `PATH` and in `~/.cargo/bin`. If it is somewhere else, set `mosaic.path`:

```json
{ "mosaic.path": "~/mosaic/target/release/mosaic" }
```

After installing or updating it, run *Mosaic: Restart Language Server*. *Mosaic: Show Output* tells what the server says.

## Settings

| Setting | Default | |
|---|---|---|
| `mosaic.path` | `mosaic` | The program: a name in `PATH`, or a path. `~` and `${workspaceFolder}` work |
| `mosaic.server.enabled` | `true` | Whether to run the language server |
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

The colors come from `editors/textmate`, and the build copies them here.
