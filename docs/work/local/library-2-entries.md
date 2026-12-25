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
| 14 `SplitPane` doesn't cut | Corrected. Both parts are cut, the line takes 1px, and 11px of it can be grabbed. Corrected here: with a long list in a `Scroll`, it was as high as the whole list and stuck out of the window, so nothing scrolled. The reason is that a `layout` can't be cut short (chapter 11), so the pane has a `min_height` |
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

## L 2 to L 63 of [the look](look.md)

Only what the library shows or could correct. What isn't here is about the checker, the tools, tests or services. "The cloud" builds the rules about the focus, layers, sticky views and limits.

| Entry | Now |
| --- | --- |
| L 2 From right to left | With `texts`, first of all `direction`. The arrow of `Page(back:)` and the chevrons point the wrong way, and Left and Right are the wrong way round in `Calendar`, `Slider` and on the line of `SplitPane`, and by the same reason in `Chart` and `Tree`. "⌘+" in a menu becomes "+⌘". Dragging the line of a `SplitPane` is right, and so are the places of all components that I painted |
| L 3 `focus.to` | With the cloud |
| L 4 What is marked, scrolled into view | `Scroll` has no `position` yet, so the repairs in `EntryPanel` and `Combobox` stay |
| L 5 Layers at the edge | A layer still touches the edge, so the repairs in `Menu`, `Popover`, `Tooltip` and `MenuButton` stay. Corrected here: a wide `Menu` or `Popover` in a narrow window touched the edge at its start, and a high one the edge above or below. What is higher than half of the window and opens upwards stands 12px from its button, in place of 4px, because a component doesn't know on which side it opens |
| L 6 How texts look in a layer | A layer in a `Primary` button is still white on white, so the panels go on to set color, font and alignment. Corrected here: `Menu` didn't, and a long entry of a `MenuButton` stood a little further in than the others |
| L 7 Whether an event is handled | `back != none` is still refused. With `language-3`. Then `Page(back:)` can be an event, and rows can tell by themselves whether they can be pressed |
| L 8, L 9, L 11 Keys and the focus | The arrow keys still stop at a view with `focusable: false`. With the cloud |
| L 12 Halves of a row that hugs | As it was: "Longer" is cut beside "2025". With the cloud |
| L 13 A button that stays whole | As it was: "Write to us" breaks beside a long sentence. `min_width: .hug` is refused. Its words are with `language-3`, its layout with the cloud, and then `Button`, `Badge` and `Switch` get it |
| L 14 Limits in percent | `max_width: 50%` is refused. As L 13 |
| L 15 Links and code in a sentence | As it was, see 15 above |
| L 16 `children.is_empty` | Not there. Nobody has it |
| L 17 The size of an `Icon` | Still 24px everywhere. Every component of the library says its size itself. With `texts` or the cloud |
| L 18 Round corners of lines | See [below](#what-needs-the-engine). `Chart` goes on to begin a new line at each sharp turn |
| L 20 A menu that opens upwards | With the cloud |
| L 21 Toasts behind a dialog | Still behind it. `Toasts` has `z: 1` here, as decided, and stands in front as soon as layers have an order |
| L 22 A view that lets presses through | `hit` isn't there. With the cloud |
| L 26 Entries that can be checked | See [below](#what-needs-the-engine) |
| L 27 A chosen radio in a dark terminal | Still a white block with `Base`, and right with `TerminalTheme`. It is `draw_mark` in `mosaic_tui` |
| L 28 Words that are too long | `Text` in a `Column` with `align: .start` still sticks out, as does a `Badge` with one long word. With `texts` |
| L 29, L 30, L 32 | `max_lines: 0` with `.ellipsis` has one line, as before. With `texts` and the cloud |
| L 31 `child.least_width` | Not there. `Bar` goes on to guess, and puts what doesn't fit into a second line in time: three bars in eleven widths from 300px to 700px had no problem |
| L 41 What is still missing | Choosing several is the part `choose` of this task. `scroll.to` and beginning at the end of a thread need L 4. A mark in a text for what was searched, and the plural, are with others |
| L 45 What does nothing | A `Badge` never cuts off its text: corrected here. Where it has too little room, its words go on in the next line. `Link(href: "#part")` still does nothing. With the cloud |
| L 50 A button that is busy | Corrected here. It is called "Save", and "Loading" is said beside the name, as its `hint`. A `hint` that a program gives the button takes that place. That what stands in a button with a `label` is read again by `spoken` is with the tests |
| L 54 `focus.to` while a sheet closes | Corrected. The focus goes where the program has sent it |
| L 57 Amounts of money | A field for them needs `read_number` of [`languages.md`](../../design/languages.md). Nobody has it |
| L 59 `Calendar`, `TimeField` and the locale | Corrected here: their descriptions say that they follow the `locale` around them |
| L 62 Letters that Inter changes | The library can't say it. It is one line in the script that cuts the fonts, and nobody has it |

## What additions 19 and 20 want from the components

| Wish | Now |
| --- | --- |
| `Card(gap:)` (71) | There, for `CardButton` too |
| `SplitPane(keep:)` (175) | Built here. `.first` as before, `.second` for messages below a text, `.share` for two halves. `size`, `greatest` and `change` are about the part that keeps its size, because nobody knows the size of the other one before the window is there. With `.share`, `size` is that of the first part to begin with, and without one it is half |
| `Menu` (177) | Built here. It is as high as its entries, if the window has room for them. If there is too little room above and below its button, it lies over it, as menus of the desktops do. `max_height` counts |
| Entries that can be checked (9) | Painted in light and dark, in 390px, from right to left and in a terminal: the check stands at the end, behind the shortcut, in a column of its own. I have left it so |
| `click` of `Button`, `IconButton` and `MenuItem` brings a `Pointer` (171) | Not yet. The library's part is one line for each, and worked. But the checker lets a button with an `href` go without a `click` only if the event has no parameter: `led_away` in `crates/mosaic_check/src/body/view/call.rs`. Without `e.sig.params.is_empty()` there, the three lines can follow |
| `Toasts` lie before a dialog (22) | See L 21 |
| Icons that point sideways, `Text(wrap:)`, `Span(raise:)`, links in a text | With `texts` |
| `min_width: .hug` for `Button`, `Badge` and `Switch` | See L 13 |
| `drag_axis` for `Slider` and `Rating`, sticky views, layers | With the cloud |

## What needs the engine

| What | What is missing |
| --- | --- |
| `Image(align:)` (26) | A property of the scene for the place of a picture that `fit` cuts or that doesn't fill its box, in the scene, in C, in a terminal, and as `object-position` on the web |
| `Stroke(join: .round)` (L 18), `Stroke(dash_offset:)` (177) | Two fields of `Stroke` in `std/core/drawing.mos`, and what paints them: `mosaic_paint`, the graphics card, the terminal and the browser's canvas. Then `joined` in `std/ui/charts.mos` goes, and `Chart` paints each line with one path |
| `Cursor.resize_diagonal_up` and `_down` (177) | Two cases of `Cursor`, and their pointers on each system: `nesw-resize` and `nwse-resize` on the web |
| Roles for entries that are checked (9, L 26) | A `.menu_item` whose `checked` isn't `.unset` has to be `menuitemcheckbox` on the web. On Linux the list of roles has "check menu item" already, and on the other desktops it is a menu item with a state. The library says `checked` for each such entry, so nothing has to change there |
