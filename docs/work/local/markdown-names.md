# Names for tables in Markdown, and links to texts that aren't there

Status: working
Updated:
Paths: `std/ui/markdown.mos`, `std/ui/markdown_look.mos`, `crates/mosaic_check/src/{assets/markdown.rs,body/texts.rs,codes/app.rs}`, `crates/mosaic_check/tests/cases/texts.txt`, `crates/mosaic_js/tests/pages.rs`, `docs/design/language.md`, `docs/guide/17-packages.md`, `spec/src/chapters/05-expressions.typ`

## Done

- **A table in `Markdown` has a name**: the words of the nearest heading above it, also in a quote, a list, a note or a tag, and "Table" where there is none. Markdown has no captions. "Table" is translated like all words of the library, with `"Table" = "Tabelle"` in `languages/de.toml`. The stop for Tab takes this name by itself, as it does for a `Table`: with a script only while there is more to see sideways.
- **Code in Markdown had a name already**, "Code in Swift" or "Code", and is a stop only while it scrolls. Nothing was changed.
- **Links to other files of the folder led to their addresses already**, with `at:` and with what stands behind `#`, and there are tests for that. Nothing was changed.
- **A link to a file with the ending `.md` that isn't there is a warning now**, `asset.missing`, at its place in the Markdown file, with a fix if a similar file is there. It is the same warning as for a picture that isn't there, also without `at:`.

## How it was tested
- **Tool 52783353072** on 6b5680a47 compiles. With its command, by hand:
  - The files of the new case in `texts.txt` give the three warnings that stand there, with their places and fixes. Links to files that are there, in code, to the web and out of the package give none.
  - The same for a folder that `[assets]` names. Of many missing files, 20 are listed, and the rest are counted.
  - A table has the name of the heading above it, and "Tabelle" in German.
- All tests of the Markdown files that the change can touch pass, among them the new one for names.
- Not run: the tests of the crates (`mosaic_check`, `mosaic_js`, `mosaic_interp`), where the new cases for links and for the stop on a page without a script are, and Tab in a browser.

## Questions

None.

## For others

- Not looked at while checking: whether the part behind `#` is there, a link to a text of the package outside of the folder, which gets no address, and links that begin with `/`. A release build for the web finds all of them on the finished pages, without the place in the Markdown file. A link that leads out of the package isn't reported either, because nobody knows what is there.
- On a page without a script, a table is a stop even if it fits, as everything is that may scroll sideways.
