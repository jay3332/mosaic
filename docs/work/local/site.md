# The site
Status: working
Updated: 2026-12-24 22:08 UTC
Paths: as on the board: `site/` and `.github/workflows/pages.yml`

On [the sixth machine](machine-6.md).

## Done

**The design.** There were three directions, each a finished landing page and a page of the guide, in light and dark and for phones.

| | |
| --- | --- |
| A, measured: the page is a drawing with its own dimensions, "Proved to fit." | ![The first screen of A](site/a-measured.png) |
| B, tiles: everything is laid from the pieces of the logo, with a joint between them | ![The first screen of B](site/b-tiles.png) |
| C, one program: the page is a Mosaic program, and the text is its comments | ![The first screen of C](site/c-program.png) |

I took B. It is the only one that nobody could mistake for the site of something else, because its shapes, colors and joints come from the logo. It carries a whole site and not only a first page: the same tiles hold a program, a table, a formula or a list, and each page has a piece of its own. It is flat color without shadows, so it is light to load, and Mosaic can draw all of it. And its logo as a progress chart says honestly how far Mosaic is. A's headline claims a proof that the command can't do yet, and its guide was like others. C is beautiful to read, but sets programs in a proportional font, which many programmers dislike.

![A page of the guide in B](site/b-guide.png)
![B in the dark and on a phone](site/b-dark-and-phone.png)
![The guides of A and C](site/guides-of-a-and-c.png)

**The pages.** `node site/build.mjs` makes 623 pages in a few seconds, without installed packages. It needs the `mosaic` command and Typst.

- The first page. Its programs are files that the check accepts, and the messages on it are what the command says while the site is built.
- The guide from `docs/guide`, and tutorials, which are being written in `site/tutorials`.
- A reference: a page for each component, type and function from `mosaic docs --json`, the chapters of `docs/design/language.md`, the command, and a page for each message with its programs.
- The specification from `spec/`, with formulas, rules, terms and codes that lead to each other. The chapters are translated by Typst itself, with another notation in `site/spec`.
- The examples with their programs, the skills for agents, and where things stand, from the README.
- Everything also as Markdown beside each page, with `llms.txt` as the list. A search without a server, light and dark, a page for wrong addresses.
- `.github/workflows/pages.yml` builds and tests on every branch and publishes only from `main`. For that, Pages has to be turned on in the settings of the repository, with "GitHub Actions" as the source.

## How it was tested

- `node site/check.mjs`: 89,077 links and their places, the structure of the HTML, one title and description each, nothing from other servers, the budgets.
- `npm test` in `site`: 24 pages of all kinds at 320, 390, 768, 1280 and 1920 px in light and dark, axe on all of them, the search, the theme, without JavaScript, layout shift, and Lighthouse on four pages.
- The first time, that found real mistakes: no result of the search could be opened, a skill had the address of a folder, and links in programs were only told apart by color. They are corrected.

What it weighs as it is sent: the first page 12 kB with style and script, a page in the middle 11 kB and the style 4 kB, the fonts 24 kB, and 22 kB more for formulas in the specification. In the first run on GitHub, Lighthouse gave 100 points for speed on all four pages, with the largest text of the first page after 0.6 s on its simulated phone.

## Questions

None.

## For others

Nothing yet.
