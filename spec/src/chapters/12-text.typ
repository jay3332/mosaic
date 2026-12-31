#import "../lib/spec.typ": *

= Text <text>

This chapter says how a string becomes lines with a width, a height and a baseline, and how text is edited. #Sec("layout") uses the results.
How the glyphs look isn't defined here: that is up to the fonts.

*What can be relied on.* The fidelity of an app (#sec("apps-fidelity")) says how alike its targets are.

#table(
  columns: (1.45fr, 1fr, 1fr, 1fr),
  table.header[][`.native`][`.balanced`][`.exact`],
  [Where a line may be broken], [same], [same], [same],
  [Height of a line, number of hard lines], [same], [same], [same],
  [Font for a family of the theme], [the platform's], [the theme's], [the theme's],
  [Width of a word], [differs], [nearly the same], [same],
  [Where a line is broken], [can differ], [can differ], [same],
  [Pixels], [differ], [differ], [same],
)

In words: the rules are the same everywhere, but their input, the width of each glyph, is only the same with `.exact`.
With `.exact`, the fonts that come with the program are the only ones used, and all of the calculations in this chapter are made by the implementation itself.

#note[If a platform makes one word 0.1px wider, a line can break earlier, and everything below moves by a whole line. #Sec("apps-fidelity") says what is promised for boxes in spite of that.]

== Fonts <text-fonts>

A `Font` describes how text looks. Its numbers are limited before they are used: `size` to 0px–10000px, `line` to 0px–100000px, `tracking` to 10000px on either side, and `weight` to 1–1000.

*Finding a font.* The fonts that come with a program are those in the folder `fonts` beside `mosaic.toml`, of its package and of all that it depends on. `family` is the name of one of them, or of one that is installed, or one of these four: `system`, `system_mono`, `system_serif` and `system_rounded`. They stand for the platform's own fonts, and with `.exact` for fonts that come with the implementation: one for `system_mono`, and another one for the other three.
Names are compared without regard to case.

+ A font that comes with the program is used before one that is installed.
+ If there is no family with the name, `system` is used.
+ In the family, the closest slant, width and weight are chosen as in CSS Fonts, level 4, section 5.2. A font with an axis for the weight is set to exactly the `weight`. Only the fonts that belong to a system are set to the closest weight that has a name there, if other programs on that system do so.
+ A character that the font doesn't have is shown in another font that has it. The choice depends on the character, on the family, on the languages of the user in their order, on `weight` and `italic`, and on the fonts used just before. If no font has it, a box is shown. An emoji is shown in color if there is a font for it.

#error-rule("asset.font", severity: "warning")[`family` in a theme is a constant that is neither one of the four names nor the family of a font that comes with the program, and the fidelity isn't `.native`.]

*Shaping.* Glyphs and their widths come from the font by the rules of OpenType, for the script and language of the text, with the features that OpenType turns on by default.
`tabular` turns on `tnum`. `tracking` is added after each grapheme cluster (UAX 29) that has a width, also after the last one, but never makes one narrower than 0. If it isn't 0, the ligatures of `liga` and `clig` are off. In scripts whose letters are connected, such as Arabic, `tracking` has no effect.
`ligatures: false` turns off `liga`, `clig` and `calt`, as `font-variant-ligatures: none` does in CSS, so that `!=` in a font for code is drawn as two signs. What the script itself needs stays, such as `rlig`. `font.code` of `Base` has no ligatures.
Widths aren't rounded to device pixels.

A `Font` has a height above the baseline and one below it. With $a$ and $d$, the ascent and descent of the font at its `size`, and $l$, its `line`:

$ "above" = a + (l - a - d) / 2 quad quad "below" = l - "above" $

In words: the line is `line` high, and the font sits in the middle of it. Text can stick out if `line` is less than what the font needs. A character from another font doesn't change the height.

#choice[Without the feature `shaping`, an implementation may leave out ligatures, contextual forms and the order of right-to-left text. The program must then be built for languages that don't need them, and the implementation must say so.]

== Line breaking <text-breaking>

A text is a sequence of characters, each with a `Font`. It is divided into #term[hard line]s after each line feed, vertical tab, form feed, carriage return, next line (U+0085), line separator (U+2028) and paragraph separator (U+2029). A carriage return followed by a line feed is one break.
A text without characters has one hard line. A break at the very end of a text starts no new line, except in a `TextInput`.

Where a line may end inside a hard line follows from the Unicode line breaking algorithm (UAX 14), with its default rules, no dictionary, and one addition. A #term[segment] is what is between two such places.
The addition is about signs that begin a word: points, commas, slashes, exclamation marks and the others of the classes IS, SY and EX. If a letter, a digit, a picture or a syllable of Hangul follows them, and a space or nothing on the hard line is before them, then a line can end before them, and none can end between them and the word. So `.app`, `/usr` and `!important` can begin a line, as in every browser. A sign that stands alone still belongs to what is before it.
A tab is a break opportunity as UAX 14 says, and is as wide as it takes to get to the next multiple of 8 spaces of the text's own font, counted from the start of the line. If that is less than half a space, it goes to the one after.

#algorithm("Break a hard line", takes: [a hard line and a width $w$], gives: [lines])[
  + While characters are left:
    + Take the longest sequence of whole segments whose width is at most $w$. Spaces at its end don't count. If it ends in a soft hyphen (U+00AD) and the hard line goes on, a hyphen is shown there, and its width counts.
    + If not even one segment fits, take as many grapheme clusters of the first segment as fit, but at least one. Spaces that follow are taken too. No hyphen is shown then, also if it was only the hyphen that didn't fit.
    + This is a line.
]

A segment that is wider than $w$ starts on a line of its own, because the sequence before it ends where it begins.
The width that counts is that of the text as it is shown, shaped with nothing before and after it on the line. Where Chinese and Japanese punctuation is half as wide (#sec("text-punctuation")), that counts too.
Spaces at the end of a line _hang_: they belong to the line, but don't count for its width, and can stick out. Those at the end of a hard line are different, because nobody put them there to divide two words: they count for the width of the line as far as they fit. So in a `Row`, the text `"Total: "` keeps its distance from a number after it. A soft hyphen in the middle of a line isn't shown.
Spaces are here U+0020, the tab, U+1680, U+2000 to U+2006, U+2008 to U+200A, U+205F and U+3000, unless a mark stands on them. U+00A0, U+2007 and U+202F keep words together and aren't among them.

`wrap` of a `Text` changes where lines end:

- `.off`: only where a hard line does, however wide it is.
- `.balance`: if a hard line has two to six lines, it is broken again with a smaller $w$, so that they are about equally long. That $w$ is the least whole number of px that gives as many lines as before, and isn't less than the width of any segment. If `max_lines` hides a part of the hard line, or it has more lines, nothing changes.

`wrap: .off` of a `Span` keeps its text together, such as a name or a command: no line ends inside of it, even if it is wider than $w$. Before and after it a line can end where it could in the joined text. The other two cases have no effect on a `Span`.

*Direction.* Each hard line is a paragraph for the Unicode bidirectional algorithm (UAX 9). Its direction is that of its first strong character, whatever the direction of the view is. Without one it runs from left to right, because all languages write "+12%" and "-10°" that way. `text_direction` of a `Text` or `TextInput` sets the direction of all its hard lines instead. That is for a text that begins with a word of another language.
An empty `TextInput` without it has the direction of the view, so that the caret is where most people will begin to write. In a `Text`, `Span`s don't isolate their text. Lines are broken first and ordered afterwards, as UAX 9 says.

== Chinese and Japanese punctuation <text-punctuation>

A bracket, comma or full stop of Chinese and Japanese text is as wide as an ideograph, but only half of that has ink. Where two such signs meet, the empty halves make a hole in the line. So one of them is set _half as wide_: it loses its empty half, and nothing else about it changes.

These are the signs:

#table(
  columns: (auto, 1fr),
  table.header[Sign][Characters],
  [#term[opening sign], empty on the left],
  [
    the opening brackets among U+3008–U+301B and U+FF08–U+FF5F, and U+301D; \
    U+2018 and U+201C, if the font has them as wide as an ideograph, with their ink in the right half
  ],
  [#term[closing sign], empty on the right],
  [
    the closing brackets among U+3009–U+301B and U+FF09–U+FF60, and U+301E and U+301F; \
    U+2019 and U+201D, if the font has them as wide as an ideograph, with their ink in the left half; \
    the dots U+3001, U+3002, U+FF0C, U+FF0E, U+FF1A and U+FF1B, if the font has their ink in the left half
  ],
  [#term[middle sign], empty on both sides],
  [
    U+00B7, U+2027, U+30FB and the ideographic space U+3000; \
    the same dots, if the font has their ink in the middle
  ],
)

Fonts put the dots where the language of the text wants them: in the middle for traditional Chinese, on the left for simplified Chinese, and for Japanese on the left except U+FF1A and U+FF1B.
Ink is in the middle if it is in neither half and at least a quarter of the width is empty on each side. A dot elsewhere is no sign.
A sign that has a combining mark or a variation selector counts as any other character.

+ An opening sign is half as wide if the character before it on its line is an opening sign, a middle sign, a closing sign that isn't in a smaller `size`, or any other opening bracket (general category Ps).
+ A closing sign is half as wide if the character after it on its line is a closing sign, a middle sign, an opening sign in a larger `size`, or any other closing bracket (general category Pe). Where they aren't signs themselves, U+2018 and U+201C count as brackets that open, and U+2019 and U+201D as those that close.
+ A closing sign that is the last character of a line, not counting spaces, is half as wide if the line fits with that and doesn't fit without it.

Which `Span`s and fonts the two characters are in doesn't matter otherwise. Middle signs always keep their width, and so does an opening sign at the start of a line.

*How wide half is* says the font, with the feature `halt` of OpenType. In a font without that feature, the sign loses what is empty on its empty side, but at most half of its width. It loses nothing if less than 40% of its width is empty there or if its ink is in the middle, as that of brackets is in some Korean fonts. Nor does a sign that is narrower than 0.8 times the font size, because it is no full-width sign. `tracking` is added afterwards, and `.justify` divides what is left after that.

The third rule never makes a box narrower: the natural width and the widest part that can't be broken (#sec("text-measuring")) count the last sign of a line in full. It applies wherever a line has to fit, so also to the one line of `.ellipsis`, but not with `.clip`. If an ellipsis is shown, the sign before it isn't the last character.
In a terminal, these signs keep their two cells.

#example[In a font of 20px, two ideographs, a closing bracket and an ideograph take 80px. With an opening bracket after the closing one they take 90px and not 100px, because the opening one is only 10px wide there. At 60px the first line has the two ideographs and the closing bracket, which is 20px wide, and at 59px it has the same characters, but the bracket is 10px wide. At 49px the bracket goes to the next line, together with the ideograph before it, because a line can't start with one.]

== Measuring <text-measuring>

A line has the "above" and "below" of the font of the text itself, so an empty line has a height too. The font of a `Span` on it only counts if its `line` is larger than that of the text. Then the line has the largest "above" and the largest "below" of all that count. So a word in a font for code, whose baseline is somewhere else, doesn't push two lines apart.
The baseline of a line is at "above" from its top. Lines follow each other without a gap.

`raise` of a `Span` moves its glyphs, and the lines under and through them, up by so many px, or down if it is negative: `Span("2", font: font.small, raise: 6px)` for the 2 in "m²". Nothing else changes. The line stays as high as it was.

#table(
  columns: (auto, 1fr),
  table.header[Asked by layout][Answer],
  [width without wrapping], [the width of the widest hard line that is shown, with the spaces at its end],
  [widest part that can't be broken], [the width of the widest segment, without spaces at its end, but with the hyphen that is shown if it ends in a soft one. At most the width without wrapping, and with `wrap: .off` exactly that],
  [height at a width $w$], [the sum of the heights of the lines that are shown],
  [baseline], [that of the first line],
)

A `TextInput` with one line is as high as one line. If its content box is higher or lower than that, the line stays in the middle, and its baseline with it. With `multiline`, its first line is at the top of the content box, as that of a `Text` is. It is as high as its lines, and higher by one after a line break at the end. It is also measured with its `placeholder` when it is empty. Its natural and least width don't depend on the text (#sec("layout-intrinsic")).

*Alignment.* `text_align` places each line in the width of the content box. `.start` and `.end` are the sides of the direction in which the view runs (#sec("style-direction")), whatever the text is: a name in Hebrew stands at the left of a list in English, below all the others. `.center` is in the middle. A line that is wider than the box starts where its paragraph does, at the left or at the right, so that its beginning is seen.
`.justify` is like `.start`, but the space that is left in a line is divided equally among its spaces (U+0020 and U+00A0), and in Chinese and Japanese text also between characters. The last line of each hard line isn't stretched.

#example[In a font in which every character is 8px wide and `line` is 20px, `"one two three"` has a natural width of 104px and a least width of 40px. At 60px it has the lines "one two " and "three". The first is 56px wide, because its space hangs. The height is 40px.]

=== In code <text-measure>

`f.measure(s, width: w, max_lines: n)` is the `TextSize` of a `Text(s, font: f, width: w, max_lines: n)` that sets nothing else. Nothing is shown for it. The arguments are limited as those of a `Text` are.

- `lines` is the number of lines that are shown, and `height` that number times `line`. A text without characters has one line.
- `width` is the width of the widest of these lines, without spaces at its end. So it is at most $w$, unless one grapheme cluster is wider. Without `width`, or with $w = infinity$, a line ends only where a hard line ends.
- At its own `width`, the text has the same lines again, unless a word was too wide for its line and had to be broken.

`f.longest_word(s)` is a width at which no word of `s` is broken: the largest `width` of `f.measure` for its parts. A part ends at a space; behind a hyphen, a dash, a slash, a soft hyphen and U+200B that a letter follows; and behind every character from U+2E80 on.

The answer depends on the arguments and on the fonts that are there. These are a cell of the window, like its size. When a font arrives, or the fonts of the system change, this cell gets another value, and whatever has measured a text follows, as #sec("execution-cells") says. The turn for it comes before the frame that shows the new fonts.
So `measure` has no effects, and can be called in a `computed`, in a view and in functions that declare nothing. In a constant and in the body of a test, it uses the fonts with which the program starts.

An implementation keeps the last answers, so that asking for the same again is cheap. This can't be seen in any other way than by time.

#stop-rule("text.unmeasured")[`measure` is called where nothing can lay out a text, such as in a JavaScript program without a page.]

#example[With the font of the example before, `f.measure("one two three")` is 104px wide and 20px high, with 1 line. `f.measure("one two three", width: 60px)` is 56px wide and 40px high, with 2 lines. With `max_lines: 1` it is 56px wide and 20px high, with 1 line.]

== Overflow <text-overflow>

`max_lines` is the greatest number of lines that are shown. `none`, the default, is one line with `.ellipsis` and any number otherwise. 0, or less, is any number in every case.

#table(
  columns: (auto, 1fr, 1fr),
  table.header[`overflow`][Lines][Least width],
  [`.wrap`], [broken as above; with `max_lines` above 0, lines after that many aren't shown], [widest part that can't be broken],
  [`.ellipsis`], [with `max_lines` of 1, or without it, one line that isn't broken; otherwise as `.wrap`. If something isn't shown, the last line ends in "…". With `wrap: .off`, every line that is too wide does], [0],
  [`.clip`], [only hard lines; with `max_lines` above 0, at most that many], [0],
)

*The ellipsis* is the character U+2026 in the font of the last character that is shown.
It is there if the last line that may be shown doesn't fit, or if anything comes after it. Then as many grapheme clusters of this line as fit together with the ellipsis are shown. Spaces just before it are left out: "word…" and not "word …". If nothing fits, only the ellipsis is shown, even if that is too wide.
If a hard line follows the last line that is shown, the ellipsis counts for the natural width.

With `.clip`, what is wider than the content box is cut at its edge. With `.wrap` a line can only be too wide if one grapheme cluster is, or with `wrap: .off`. It isn't cut.

What isn't shown is still there for assistive technology. `selectable` lets the user select what is shown, and copy it.
A selection can go over several of these texts in the same layer, in the order of the tree. When it is copied, those beside each other are joined by a space, and the others by a line break.

== Spans <text-spans>

A `Text` shows either its `text` or its children. The children block of a `Text` can contain only strings, `Span` views, parts and `let`, and `if`, `match` and `for` with these. A string is a `Span` with that `text`.
A _part_ is a call of a component whose outermost view (#sec("components-instances")) is a `Span` or a part, in every case of an `if` or `match` that shows a view there; in a case beside such a one, a string counts as a `Span`, and strings alone make no part. It has the state and events of any component. The arguments that every view takes are those that a `Span` can have. Where a part stands outside of a `Text`, it is the only child of a `Text` without arguments.
A property of a component can have the type `TextPart`. In the braces for it stands what can stand in the children block of a `Text`, and it is shown there by its name. It has no default: if none is given, nothing is there. `TextPart` is no type for anything else, and the name can only be shown in a `Text` or be given to another `TextPart`.
All of them are joined to a single text, in order and with nothing in between. So a line can only break between two spans where it could in the joined text.

A `Span` can set `color`, `font`, `background`, `radius`, `underline`, `strikethrough`, `wrap`, `raise`, `href`, and `on click`. What it leaves out is that of the `Text`. A larger `line` of its font makes the lines higher that it is on (#sec("text-measuring")).
Its `background` is behind its glyphs, and before everything that is behind the text. On each line it goes from the first glyph of the `Span` to the last one, without spaces that hang past the end of the line, and from the "ascent" to the "descent" of its font. Each such piece is painted for itself, as the background of a box of this size with this `radius` is. It changes neither lines nor widths. In a terminal it fills the cells of the glyphs.
Other universal arguments have no effect on a `Span` and are the error below. A `Span` has no box: it is hit where its glyphs are, from the top to the bottom of the line. A `Span` with `href` or `on click` is a control (#sec("input-controls")).

#error-rule("text.children")[Something other than what is named above is in the children block of a `Text` or in the braces for a `TextPart`, or a `Text` has both `text` and children, or a `Span` is outside a `Text` and not the outermost view of a component, or it or a part has an argument that has no effect, or a component that is a part has `semantics` or asks for `self.width` or `self.height`, or a `TextPart` has a default, or `TextPart` or a property with this type is used in another way than above.]

#example[Here "terms" can be clicked, and the full stop never starts a line.
```mosaic
Text(font: font.small) {
  "By going on you accept the "
  Span(text: "terms", href: "/terms", underline: true)
  "."
}
```]

#example[A word that somebody has searched for.
```mosaic
Text {
  "The "
  Span("lighthouse", background: color.selection, radius: 2px)
  " is open from May on."
}
```]

== Editing <text-editing>

A `TextInput` shows its `value`, and tells the program what the user wants it to be. The program decides.

#algorithm("Edit", takes: [the text $t$ that the user's action would give])[
  + If `read_only` or `disabled` is set, stop.
  + Without `multiline`, leave out line breaks in what is inserted. With it, turn each of them into one line feed.
  + If `max_length` is above 0 and $t$ has more characters than that, leave out as many grapheme clusters at the end of what was inserted as needed. Text that was there before is never cut.
  + If $t$ is `value`, stop. Otherwise run `change(t)` as a turn.
  + Show `value` as it is after the turn. If the handler didn't take $t$, that is the old text.
]

The caret is then as far from the end of the text as it was in $t$, but not before the start. So a handler that writes `value = v.upper()` or puts spaces into a number leaves it where the user expects it. With a `selection`, the caret is where that says (#sec("text-field-selection")).
`value` can be changed at any time, also to more than `max_length`. This runs no `change`.

*Composing.* An input method can show text that isn't final yet. While it does, `change` runs for every step with the text as it is on the screen, but what is on the screen stays, whatever `value` is. `max_length` and `value` are applied when composing ends. It ends too when the focus leaves the field, and when a view with a `command` is pressed, which leaves the focus there (#sec("input-commands")).
An input method can also compose a word again that is in the text already. The word stays until something else is composed in its place, and if nothing is, nothing has changed. Undo brings back the word as it was.
Keys that the input method uses reach no handler. Those that type a character reach only handlers on the field (#sec("input-keys")).

*Caret and selection.* Positions are between grapheme clusters, and a caret moves over a whole cluster. At a place where a line is broken there are two positions on the screen for one in the text. The end of the line is shown after moving to it with End or by a press there, otherwise the start of the next line.
Tab selects the whole text of a `TextInput` that it reaches. A field that gets the focus from code has the caret where it was last, and at the end if it never had one.
A press puts the caret at the nearest position. Two presses select a word, run of spaces or punctuation mark (UAX 29), three a hard line, and moving the pointer after that extends the selection by these units.

#table(
  columns: (1fr, auto, auto),
  table.header[Keys, with Shift to select][Apple systems][Elsewhere],
  [one cluster, as seen on the screen], [Left, Right], [Left, Right],
  [one word], [Option Left, Right], [Control Left, Right],
  [start or end of the line], [Command Left, Right], [Home, End],
  [one line, at the same place sideways as at first], [Up, Down], [Up, Down],
  [start or end of the text], [Command Up, Down], [Control Home, End],
  [delete the cluster before, after], [Backspace, Delete], [Backspace, Delete],
  [delete the word before, after], [Option Backspace, Delete], [Control Backspace, Delete],
  [select all, copy, cut, paste, undo], [Command A, C, X, V, Z], [Control A, C, X, V, Z],
  [redo], [Command Shift Z], [Control Shift Z, Control Y],
)

At the end of a line, Left and Right go on with the line after it or before it, as the direction of its hard line says. So each of them comes past every place once, unless hard lines of both directions follow each other. An empty hard line counts here like the text before it.
Up on the first line goes to the start of the text, and Down on the last line to the end. If there is a selection, Left and Right without Shift go to its ends, and typing replaces it.
Moving by a word goes to its end, or back to its start. On Windows it goes to the start of the next word or punctuation mark, or to the end of the hard line.

*Nothing to do.* Undo and redo without a step, and copy without a selection, aren't used by the field. They go on in the table of #sec("input-key-defaults"), for example to a command with the same keys. Cut stays in the field.

*Submit.* Enter calls `submit` if the view has a handler for it. With `multiline`, Enter inserts a line feed, and Enter with Command or Control calls `submit`. With `multiline` and `enter_submits`, plain Enter calls `submit` too, and Shift Enter inserts a line feed. Without `multiline`, `enter_submits` has no effect. A keyboard on the screen may say on the key what it does.

*Secure.* `input: .password` and `.new_password` set `secure`, unless it is given. With `secure`, "•" is shown for each grapheme cluster, the text can't be copied or cut, moving and deleting by a word go to the start or the end, and assistive technology isn't told the text.

`input` says what kind of text is expected. It chooses the keyboard of a phone and what the system offers to fill in. It never rejects a character.
A field with one line scrolls sideways to keep the caret in sight, and so does the nearest `Scroll` around any field.

=== The selection of a field <text-field-selection>

A `TextInput` has the property `selection` with the type `TextRange?`. With `none`, the default, the field keeps the selection itself, and `selection_change` never runs.

Otherwise the field shows what `selection` says. It counts characters in `value`, as `slice` does, or the dots with `secure`. A place behind the end counts as the end. A place inside of a grapheme cluster counts as its start, or as its end if it is the `end` of a range that isn't empty. The caret is at `start` if `caret_first` is `true`, and otherwise at `end`.

#algorithm("Select", takes: [the range $r$ that the user's action would give])[
  + If $r$ is what is shown, stop. Otherwise run `selection_change(r)` as a turn.
  + Show `selection` as it is after the turn.
]

- *One turn.* If an edit gives the text $t$, the handlers for `selection_change` run with the selection in $t$, and right after them those for `change` with $t$, in the same turn. So a handler for `change` that wants the caret elsewhere sets `selection`, and that counts.
- *A text that isn't taken.* If `value` is the old text after such a turn, and `selection` is the new range, `selection_change` runs once more, with the range before the edit, and before anything is shown.
- *Composing.* While an input method shows a text that isn't final, the range that is told is the end of that text. What `selection` says then is shown when composing ends.
- *The program.* When the program changes `selection` or `value`, `selection_change` doesn't run. It doesn't move the focus either.

#example[A button that writes stars around what is selected. The focus stays in the field, and the caret is behind the stars.
```mosaic
import std.input.{Command, Shortcut, TextRange}
import std.ui.{Button}

component Bold {
  state text = "Hello"
  state selection = TextRange()

  func bold() {
    let more = "**${text.slice(selection.start, selection.end)}**"
    text = "${text.slice(0, selection.start)}$more${text.slice(selection.end)}"
    selection = selection.after(more)
  }

  Column {
    TextInput(label: "Text", value: bind text, selection: bind selection)
    Button(command: Command("Bold", keys: Shortcut("b"), run: bold))
  }
}
```]

#choice[An implementation may use the platform's own shortcuts, menus and handles for editing in addition to those in the table. How many steps can be undone, and what a step is, isn't defined, except that undoing calls `change` like any other edit.]
