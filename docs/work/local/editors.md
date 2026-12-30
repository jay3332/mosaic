# Packages for editors
Status: working
Updated: 2026-12-30 06:49 UTC
Paths: editors/. Outside of them, each in a commit of its own: `editors/vscode/src/server.ts`, `editors/vscode/test/server.test.mjs`

## Done
- **Neovim:** folds didn't work at all. The rules for them were there, but nothing told Neovim to use them, so `:set foldmethod=expr` did nothing. Now it does what the instructions say, with a test. Files that end with `.mosaic` are found from imports. Indentation was corrected where it differed from the sources.
- **Visual Studio Code:** if the language server doesn't start, two messages of the library appeared ("Pending response rejected since connection got disposed"). Now there is one, from the extension, with a button for the output. A server that never ran isn't started again. One that ends five times in three minutes isn't either, and people are told. Files that end with `.mosaic` are watched too.
- **TextMate:** strings in patterns have their color. The same source makes the grammars for Sublime Text and Typst.
- **Tree-sitter:** `with` and `at` of `render` in either order. The shared branch had the same at the same time, and its version stayed.
- The test with the language server can be loaded again with version 3.18 of the protocol package. It is skipped while `mosaic` has no command `lsp`; before, it waited forever.
- **Memory of foreign functions:** `count:` and `free:` behind a result or an `out` value, as in `-> Bytes? count: size(row, column)` and `out problem: string? free: "free"`. The grammar for tree-sitter reads them, and all others color them as `close:` and `cancel:`. `out count: int` and `private free: int` stay names. In run 52697359072 tree-sitter's own tests passed, with all sources of the repository. The tests of TextMate, highlight.js and Prism found one other thing: the default in `case bytes(Bytes, type: string = "")` had no color of a string. That is repaired in the grammar for TextMate, but its files, and those for Sublime Text, were changed by hand there and no run has checked them yet. The copy for the specification, `spec/assets/mosaic.sublime-syntax`, was old and is the same again.

## How it was tested
- `npm install && npm run build && npm test` in `editors/`: all tests pass but one, which is skipped (the language server), and 96 of 96 sources parse.
- Neovim 0.12.5, set up as the instructions say, with nothing else (0.11, the oldest that should work, wasn't tried): all 76 files in `examples/`, `std/` and `tests/` in light and dark have colors, parse and fold. Commenting a line works. Indenting all 17,709 lines again changes none.
- Visual Studio Code 1.139: packaged, installed into a profile of its own, looked at in light and dark with `examples/chat.mos` and a file that ends with `.mosaic`. Also with a program that has no server, and with a server that ends again and again. Indentation, brackets and comments only through the tests of the settings, not by typing.
- Helix 25.07.1, as the instructions say, but with the grammar from the shared branch: `--health` finds everything but the program, and there are colors in light and dark.

Not tested: Zed and Sublime Text as programs. They aren't on this computer, and only the comparisons in `npm test` cover them. Nothing with a real language server.

## Questions
1. Publishing needs Jay: a publisher in the Visual Studio Marketplace, an account at Open VSX, one at npm for highlight.js and Prism, and pull requests for Zed and Package Control. The package for Visual Studio Code is built with `npm run package --workspace vscode` and could go out as it is, but I would wait until `mosaic lsp` is there.

## For others
- `mosaic lsp` doesn't exist yet: `crates/mosaic_lsp` is there, but `mosaic_cli` doesn't have the command. With `mosaic` in the `PATH`, Neovim says for each start that the client quit with exit code 2. `vim.g.mosaic_lsp = false` prevents it.
- `editors/README.md` says that the language server is part of the program. That is true only with that command.
- Helix and Zed take the grammar from `main`, so their instructions work once this is there.
