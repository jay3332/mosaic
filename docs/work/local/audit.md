# `mosaic audit`

Status: working
Updated: 2026-12-28 12:53 UTC
Paths: `crates/mosaic_tools/src/audit`, `crates/mosaic_cli/src/commands/audit.rs`, `crates/mosaic_scene/src/input`, `docs/guide/19-shipping.md`, `docs/design/tools.md`

Step 4 of [standards.md](../../design/standards.md#6-steps), without what needs a browser.

## Done

- `mosaic audit` has a line for each of the 55 criteria: broken, held, for a person, or about nothing in this program.
- It takes what the compiler and the prover say, and tries the program as it starts and at the end of each test: 1280 px in light and dark, 320 px, text at 200%, and the way of Tab.
- `audit.md` has the questions, each with its places. An answer has a name and a day, and counts until the declarations around these places change. `audit.json` is for programs. `--complete` fails while a question is open.
- `@allow` counts here too, and all exceptions are listed with their reasons.
- `Scene::tab_stops` and `Scene::is_covered`.

## How it was tested

Not yet.

## Questions

- What a question asks, and what it is about, is my reading of WCAG. Somebody who does audits for a living has to go through `questions.rs` once.
- 2.1.1 counts as held if nothing is found that the keyboard can't reach. Whether everything can also be *done* with it isn't tried.

## For others

- Missing: axe and Lighthouse for pages, more space between letters and lines (1.4.12), flashes (2.3.1), what appears on hover (1.4.13), messages about mistakes (3.3.1). They are questions for a person until then.
- `mosaic mcp` doesn't have it as a tool yet. An agent can run the command.
