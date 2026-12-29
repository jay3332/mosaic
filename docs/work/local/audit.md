# `mosaic audit`

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `crates/mosaic_tools/src/audit`, `crates/mosaic_cli/src/commands/audit.rs`, `crates/mosaic_scene/src/input`, `docs/guide/19-shipping.md`, `docs/design/tools.md`

Step 4 of [standards.md](../../design/standards.md#6-steps), without what needs a browser.

## Done

- `mosaic audit` has a line for each of the 55 criteria: broken, held, for a person, or about nothing in this program.
- It takes what the compiler says, and tries the program as it starts and at the end of each test: 1280 px in light and dark, 320 px, text at 200%, and the way of Tab.
- `audit.md` has the questions, each with its places. An answer has a name and a day, and counts until the declarations around these places change. `audit.json` is for programs. `--complete` fails while a question is open.
- `@allow` counts here too, and all exceptions are listed with their reasons.
- `Scene::tab_stops` and `Scene::is_covered`.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- Tool 52298369905 built the first version. With it, here: `mail`, `todo`, `checkout`, `chat`, `conduit` and `syncups`, 0.7 to 24 seconds each. What was wrong with that is corrected since, and not built yet.

## Questions

- What a question asks, and what it is about, is my reading of WCAG. Somebody who does audits for a living has to go through `questions.rs` once.
- 2.1.1 counts as held if nothing is found that the keyboard can't reach. Whether everything can also be *done* with it isn't tried.

## For others

- Missing: axe and Lighthouse for pages, more space between letters and lines (1.4.12), flashes (2.3.1), what appears on hover (1.4.13), messages about mistakes (3.3.1). They are questions for a person until then.
- `mosaic mcp` doesn't have it as a tool, against the design: each tool is read in every conversation, and `test` and `prove` aren't there either. An agent runs the command.
- `--text-scale` was wrong for fields, switches and all that is made of the sizes of controls: what the optimizer had worked out from tokens stayed as it was. The audit has found it, and it is corrected here, in `crates/mosaic_interp/src/runtime/theme.rs`.
