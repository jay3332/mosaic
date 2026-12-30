# Pages made by Mosaic

`run.mjs` measures Mosaic as soon as this directory holds, for one or more of the programs `hello`, `counter`, `rows` and `todo`:

```
apps/mosaic/<program>/index.html   required
apps/mosaic/<program>/app.js       if the page needs a script
apps/mosaic/<program>/app.css      if there are styles outside index.html
apps/mosaic/<program>/bench.json   if things are found by other selectors than the ones below
```

Those directories are build output, so git ignores them. Only the first three files count towards the size, `app.css` even when the page doesn't use it, so don't leave an old one behind; others that they load are served. Files are asked for relative to `index.html`. 

`run.mjs` makes them with `mosaic build` if the variable `MOSAIC` names the command. The sources are `<program>.mos` here, or in [`bench/native/apps/mosaic`](../../../native/apps/mosaic) if they are the same as those of the native programs, and `<program>.json` becomes `bench.json`.

## What the programs do

The hand-written variant (`../vanilla`) is the reference. After each step in `programs.mjs`, a page must say the same: this is checked, and a variant that is wrong isn't timed. It doesn't have to use the same elements. The table says `same` when it does (inside `#main`), and `content` when only what it says is equal.

- **hello**: the text “Hello, world” and nothing else.
- **counter**: a number that starts at 0, a button that takes one off and is disabled at 0, and one that adds one.
- **rows**: the table of js-framework-benchmark. Six buttons: create 1,000 rows (instead of those there), create 10,000, append 1,000, add ` !!!` to the label of every 10th row from the first, clear, and swap the 2nd with the 999th row (nothing happens with fewer than 999). A click on a label selects that row, and one on the cross removes the row.
  At most one row is selected, and none after creating. Rows must be keyed by their id, which counts up from 1 and is never used again.
- **todo**: a list with a text field, add (disabled without text; spaces around it are dropped), a check box per item, the filters all, open and done, “n left”, and edit and delete per item. Edit shows a focused field instead of the item: Enter saves, or deletes the item when nothing is left, Escape and leaving the field cancel.
  “Nothing here” is there when no item is shown, and “Clear done” when an item is done.

Labels come from `shared/data.js`. Every new row takes three words, an adjective, a colour and a noun, with one generator that starts at 1 and is never reset:

```
seed = seed * 2141 % 1000003     # always below 2^31 before the remainder
word = words[seed % words.count]
```

## Where things are

| Program | Name and selector |
|---|---|
| counter | `count` `#count`, `less` `#less`, `more` `#more` |
| rows | `run` `runlots` `add` `update` `clear` `swaprows`: the id of the same name. `row` `#tbody > *`. Inside a row: `id` `:scope > :nth-child(1)`, `label` `:scope > :nth-child(2) > a`, `remove` `:scope > :nth-child(3) > a`. `selected` `.danger, [aria-selected=true]`, matched against the row |
| todo | `draft` `#new`, `add` `#add`, `all` `open` `done` `#show-…`, `left` `#left`, `empty` `#empty`, `clear` `#clear-done`, `item` `#list > *`. Inside an item: `toggle` `.toggle`, `text` `.text`, `edit` `.edit`, `remove` `.delete`, `editor` `.editor` |

Check boxes and filters may be real ones (`checked`) or have `aria-checked`, `aria-pressed` or `aria-selected`. Text fields must be `<input>`. To find things in another way, name them in `bench.json`:

```json
{ "selectors": { "row": "#rows > *", "label": "[role=button]:nth-of-type(1)", "remove": "[role=button]:nth-of-type(2)" } }
```

Then run, in `bench/web`:

```sh
node run.mjs --only check --variants mosaic      # is it right?
node run.mjs --variants mosaic --programs rows   # against the hand-written one
```
