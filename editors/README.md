# Mosaic in editors and on websites

| | Colors | Language server | Install |
|---|---|---|---|
| Visual Studio Code | yes | yes, with preview | [below](#visual-studio-code) |
| Neovim 0.11 or later | yes | yes, with preview | [below](#neovim) |
| Helix | yes | yes | [below](#helix) |
| Zed | yes | yes | [below](#zed) |
| Sublime Text | yes | with the LSP package | [below](#sublime-text) |
| Websites | yes | | [below](#websites) |
| Typst | yes | | [below](#typst) |

Colors work without anything else. Completion, problems, renaming and formatting come from the language server, which is part of the `mosaic` program (`mosaic lsp`): put `mosaic` in your `PATH`. Every other editor that speaks the Language Server Protocol can start it the same way, for files that end in `.mos`. Going to a definition in the standard library opens a copy that can only be read.

## Visual Studio Code

```sh
cd editors
npm install
npm run package --workspace vscode
code --install-extension vscode/*.vsix
```

[vscode/README.md](vscode/README.md) lists the settings, commands and tasks.

## Neovim

Needs the [tree-sitter program](https://tree-sitter.github.io/tree-sitter/) and a C compiler, once:

```sh
tree-sitter build -o editors/neovim/parser/mosaic.so editors/tree-sitter-mosaic
```

Then add the folder to your `init.lua`:

```lua
vim.opt.runtimepath:append('~/mosaic/editors/neovim')
```

This gives colors, folds (`:set foldmethod=expr`), indentation, comments that continue on the next line, the language server and `:MosaicPreview`, which opens the component under the cursor in your browser. `vim.g.mosaic_lsp = false` before that line leaves the server out.

## Helix

```sh
cat editors/helix/languages.toml >> ~/.config/helix/languages.toml
cp -r editors/helix/runtime ~/.config/helix/
hx --grammar fetch
hx --grammar build
```

`hx --health mosaic` tells whether everything is found. To build the grammar from this folder instead of GitHub, write `source = { path = "/…/mosaic/editors/tree-sitter-mosaic" }`.

## Zed

Run *zed: install dev extension* and choose `editors/zed`. It needs Rust, installed with rustup. Another place for the program goes into Zed's settings:

```json
{ "lsp": { "mosaic": { "binary": { "path": "/…/mosaic", "arguments": ["lsp"] } } } }
```

## Sublime Text

Copy `editors/sublime/mosaic.sublime-syntax` and `editors/sublime/Comments.tmPreferences` into a folder `Mosaic` in *Preferences: Browse Packages*. For the language server install the package *LSP* and add to its settings:

```json
{
  "clients": {
    "mosaic": {
      "enabled": true,
      "command": ["mosaic", "lsp"],
      "selector": "source.mosaic",
      "semantic_tokens": {
        "component": "support.class.component.mosaic",
        "state": "variable.other.state.mosaic",
        "token": "support.type.property-name.mosaic"
      }
    }
  }
}
```

`"semantic_highlighting": true` beside `clients` turns on the colors that know what a name means.

## Websites

[Shiki](https://shiki.style) has the most exact colors, because it reads the grammar of Visual Studio Code:

```js
import { createHighlighter } from 'shiki';
import mosaic from './mosaic.tmLanguage.json' with { type: 'json' };

const highlighter = await createHighlighter({
  themes: ['github-light', 'github-dark'],
  langs: [{ ...mosaic, name: 'mosaic' }],
});
const html = highlighter.codeToHtml(code, { lang: 'mosaic', themes: { light: 'github-light', dark: 'github-dark' } });
```

`textmate/mosaic.tmLanguage.json` is that file. `node textmate/preview.mjs page.html examples/*.mos` shows what it does with some files.

[highlight.js](https://highlightjs.org) 11 takes `highlightjs/mosaic.js`:

```js
import hljs from 'highlight.js/lib/core';
import mosaic from './mosaic.js';

hljs.registerLanguage('mosaic', mosaic);
```

[Prism](https://prismjs.com) 1 takes `prism/mosaic.js`:

```html
<script src="prism.js"></script>
<script src="mosaic.js"></script>
<pre><code class="language-mosaic">…</code></pre>
```

Both need a browser from 2023 or later, for expressions that look behind.

## Typst

```typst
#set raw(syntaxes: "mosaic.sublime-syntax")
```

The file is `sublime/mosaic.sublime-syntax`. Code blocks marked `mosaic` have colors after that.

## Working on this folder

Two grammars are written by hand, and everything else follows from them:

| Written by hand | Made from it |
|---|---|
| `tree-sitter-mosaic/grammar.js` and `src/scanner.c` | `src/parser.c` and the other files of `src` |
| `tree-sitter-mosaic/queries` | the queries for Neovim, Helix and Zed, apart from those in the formats of one editor |
| `textmate/build.mjs` | `mosaic.tmLanguage.json`, also for Visual Studio Code, `mosaic.sublime-syntax`, also for the formal specification |
| `highlightjs/mosaic.js`, `prism/mosaic.js` | |

```sh
npm install
npm run generate --workspace tree-sitter-mosaic   # after a change of grammar.js
npm run build                                     # after any other
npm test
```

The tests compare all of them on every Mosaic file in the repository: they have to agree on what is a comment, a string and a keyword. Some of the tests need another program and are skipped without it: Neovim (`nvim`, or `NVIM_PROGRAM`), the Python package `typst`, and `mosaic` for those of the language server (built in `target/`, or `MOSAIC_PROGRAM`).

When a word becomes a keyword or stops being one, change `grammar.js`, `queries/highlights.scm`, `textmate/build.mjs`, `highlightjs/mosaic.js` and `prism/mosaic.js`.
