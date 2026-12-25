# What is true now about what the site and the look have found

For [`library-2`](library-2.md). Each entry was tried again with the components as they are now: a small program, painted in light and dark, wide and narrow, with clicks and keys in it. The words "corrected" and "corrected here" mean that the program of the entry does the right thing now, before this part or because of it.

## Entries 1 to 32 of [the site](site.md)

| Entry | Now |
| --- | --- |
| 1 `Chart`: numbers and names | Corrected. Each number has its middle on its line, each name stands below its value, all of it inside of the chart, and the box with the values stands beside the pointer on the side with more room |
| 2 `Combobox` loses what was typed | Corrected. A name that fits exactly is taken when the focus leaves, Tab takes the marked entry and goes to the next field, and the list closes. The options are no stops |
| 3 `Dialog` without `actions` | Corrected. It has a cross, which has the focus if there is nothing else, and "Dinner at eight" is as dark as in the other fields |
| 4 Disabled controls | Corrected. All 21 controls that can be disabled are paler, and none answers to the pointer |
| 5 `Table`: `select` without `selectable` | Half. Rows that can't be pressed are no stops any more. `on select` without `selectable: true` is still never called, and nobody says so: a component can't ask whether an event is handled. `back != none` for that (L 7) is with `language-3`, and then `selectable` can follow from it |
| 6 Colors under the pointer in the dark | Corrected. The words on `Primary` and `Danger` stay white, "Cancel" keeps its edge, and a button that is on stays recognizable |
| 7 The ring of the focus is cut off | Corrected. I went through 17 stops of eleven components with Tab, and each ring is whole |
| 8 A click on the label | Corrected for all seven kinds of fields |
| 9 What people who listen don't hear | `Field` around two fields is a group with its name. `Sparkline` with a `label` says "From 1 to 2, last 1.5", and without one it is left out, as its description says. An entry of a menu has `checked`, but on the web and the desktops it still has the role of an entry that can't be checked: see [below](#what-needs-the-engine). A `Chart` and the `Heading` above it are both heard, as a picture and its title are. Of several `Skeleton`s, all but one need `hidden: true`, which the description says |
| 10 Numbers from outside | With others. `json.decode` still takes `null` for a `float`: a rule of [additions 19](../../design/additions.md#19-what-the-web-site-and-a-second-look-at-the-library-asked-for) that no part of this task has. `int.from(price)` gives `none` where `round()` stops |
| 11 `Switch` in a `ListRow` | Corrected. `hide_label` for all controls, and a `Switch` straight in a `RowGroup` is a row by itself |
| 12 `RowList` takes only data | Corrected with `RowGroup`, and with `selectable` and `selected` for `RowList` |
| 13 `Badge`, `Keys`, `Code`, `Link` | Corrected. They are as wide as their words, also in a cell and at its end |
| 14 `SplitPane` doesn't cut | Corrected. Both parts are cut, the line takes 1px, and 11px of it can be grabbed |
| 15 A link in a sentence | As it was. A `Span` with an `href` looks like the words around it, and `Code` can't stand in a `Text`. With `texts` and `language-3` |
| 16 What a `Grid` can't say | With the part `grid` of this task |
| 17 The title of a `Disclosure` | Corrected. It gets as many lines as it needs |
| 18 Popover and palette at the edge | Corrected in the library, with 8px on each side, also from right to left. When layers keep away by themselves (L 5), four repairs can go |
| 19 `DropZone` under every mouse | Corrected. It lights up only when files are held over it |
| 20 `Pagination` moves its arrow | Corrected. "Next page" stays at its place, and in a window of 320px "160 of 1240" stands between the arrows |
| 21 Data colors | With the part `asset` of this task |
| 22 Too faint, too small | Corrected. Stars and dots have at least 3.07 to 1 in light and 3.56 in dark, what is left of a `Progress` 1.54, a neutral `Badge` can be seen on `surface_sunken`, `Heading(level: 3)` has 16px, `Rating(average: 3.6)` shows parts of stars, and `IconButton` has `use Large` |
| 23 `Page` and the way back | Corrected with `back` |
| 24 Texts in addresses | With the part `core` of this task |
| 25 `asset.text` | With the part `asset` of this task |
| 26 `Image(align:)` | See [below](#what-needs-the-engine) |
| 27 `notifications.ask()` | With the part `platform` of this task |
| 28 Rounding of `Duration` and `px` | With the part `core` of this task |
| 29 A list of all icons | With the part `asset` of this task |
| 30 Formulas | With `texts`: first `Span(raise:)`. A view for formulas is for later |
| 31 Buttons of a dialog in a terminal | Corrected with `TerminalTheme`: each is one line, with its words in it. Without that theme, a button with a filled ground is two lines high, and a line can't be in the middle of two |
| 32 Small things | All corrected but the last: the "+" goes on while it is held, `NumberField` has `hint` and `error`, buttons in a `Callout` keep their distance, the footer of a `SidebarLayout` stands at the bottom, the numbers of a `Donut` stand beside their names, there is `color.text_warning`, a chosen option has a white middle in the dark, `row:` explains the options of a `RadioGroup`, the crosses end where the fields end, bars are round at their end only, and the `text` of a `DropZone` is paler than its `title`. `keys` of a `Command` is still only a text: shortcuts that are written once are number 15 of "What is still missing" in the additions |
