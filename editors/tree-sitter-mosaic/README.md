# tree-sitter-mosaic

A [tree-sitter](https://tree-sitter.github.io/tree-sitter/) grammar for [Mosaic](https://github.com/jay3332/mosaic). It parses every file in `std` and `examples` and the examples in the documentation without errors, and keeps the rest of a file intact while a line is half typed.

```sh
npm run generate     # writes src/parser.c
npm test
npm run playground   # shows the tree of what you type, in the browser
```

- `grammar.js` holds the rules. Most keywords are only that in some places, so a rule that takes a name also takes the words that are keywords elsewhere.
- `src/scanner.c` decides what depends on more than the next word: where a line break ends a statement, whether `state` starts a declaration, whether `<` opens type arguments, and the text in strings and comments.
- `queries` follow the names of [Neovim](https://neovim.io/doc/user/treesitter.html#treesitter-highlight-groups). `scripts/port-queries.mjs` writes them for Helix and Zed, which have other names and another order of precedence.
- `test/corpus` has a tree for every construct, `test/highlight` and `test/tags` check the queries, and `test/sources.mjs` parses all Mosaic in the repository.

A block of children belongs to a name that starts with an upper-case letter. This is why `if x { … }` and `Row { … }` can be told apart.
