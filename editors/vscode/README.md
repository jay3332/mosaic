# Mosaic for Visual Studio Code

[Mosaic](https://github.com/jay3332/mosaic) is a language for user interfaces. Files end in `.mos`.

- **Colors** for the whole language, also in Markdown code blocks marked `mosaic`.
- **Snippets**: `component`, `state`, `match load`, `for`, `template`, `theme`, `test` and more.
- **While you type**, with the `mosaic` program: problems and fixes, completion, hover, definitions, references, renaming and formatting.
- **[Preview](#preview)**: *Mosaic: Open Preview* (`Ctrl+K V`, or `Cmd+K V` on a Mac) runs the program beside its source, while you write it.
- **Agents**: the agent in the editor gets the guides about Mosaic, and tools to look things up, to check, and to see a component as text or as a picture. Nothing has to be set up.
- **Tasks**: *Terminal: Run Task* offers `mosaic: check` and `mosaic: test`, and lists what they find under *Problems*.

## Preview

The panel shows the component that the cursor is in, or the app. It runs, so you can click and type in it, and after each change it goes on where it was, saved or not. While there are errors, the last picture goes on, and a line below says so.

- **Another component**: choose it at the top left. The pin beside it makes the panel stay with its component instead of following the cursor. *Mosaic: Open Another Preview for This Component* opens one more panel that stays.
- **From the picture to the source**: hold `Alt` (`Option` on a Mac) and click a view, and the cursor goes to its line. With the keyboard, `Alt+Enter` does this for the view that has the focus.
- **Size, light and dark** are at the top right. A phone or a tablet that is larger than the panel is shown smaller.
- **Properties, theme, language and services**, if the program has any to choose, are behind the button beside them. Values that nobody has given are made up, and are in italics.
- **The keyboard** belongs to the program while it has the focus. `Esc` and then `Tab` leave it.

A program in the panel reaches nothing outside of it: no network, no files. Stand-ins take the place of such services, and a line below says which ones. What it prints, and why it stopped, is there as well.

Pictures and fonts out of files aren't shown yet.

## The mosaic program

All but colors, snippets and the guides need `mosaic`, the preview one that is as new as the extension. The extension looks for it in `PATH` and where it is usually installed. If it is somewhere else, set `mosaic.path`:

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
node ../playground/build.mjs --show --fast    # once, and after changes in Rust: what runs programs in the preview
cd vscode
npm run watch      # then press F5
npm test
npm run package    # makes a .vsix
```

The colors come from `editors/textmate` and the guides from `skills/`, and the build copies them here.

| Place | What it is |
|---|---|
| `src/` | The extension. `feed.ts` asks the language server for what a panel shows, and `preview.ts` has the panels |
| `panel/` | The page in a panel. `src/messages.ts` is what both say to each other |
| `../../playground/` | `show.wasm`, which runs programs, and the `Stage` around it, which the page shares with the playground |
| `../textmate/` | The colors. The build copies them here |
| `test/panel.test.mjs` | The page in Chromium, without the editor. Needs `show.wasm` and [Playwright](https://playwright.dev), wherever it is: `NODE_PATH=<folder> npm test`. Without them it is skipped |
| `test/desk.test.mjs` | The same with a real `mosaic lsp` and files on the disk, as somebody uses it who writes a program. Needs `mosaic` in `target/`, or `MOSAIC_PROGRAM=<mosaic>` |

The page may only load its own files, and it begins its thread from a text that is in it, because pages of extensions can't begin threads from files.
