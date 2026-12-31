# Standards that can be asked for: WCAG 2.2 AA, search and answer engines, Lighthouse

**A direction of December 2026.** Steps 1 and 2 of [section 6](#6-steps) are built, and what works today is in section 1. Of step 4, [`mosaic audit`](tools.md#standards-audit) goes through all criteria of WCAG and asks a person for the rest, but not yet through a page with axe or Lighthouse, so nothing measures `lighthouse`. Jay asked that a program can meet these standards fully if somebody wants it to.

- [In short](#in-short)
- [1 Where Mosaic stands](#1-where-mosaic-stands)
- [2 Asking for it](#2-asking-for-it)
- [3 WCAG 2.2 AA](#3-wcag-22-aa)
- [4 Pages that are found](#4-pages-that-are-found)
- [5 Speed](#5-speed)
- [6 Steps](#6-steps)
- [7 Not known](#7-not-known)

## In short

- **What costs nothing is always on**, for everyone. A program shouldn't have to ask for names of controls or a description of its page.
- **Two lines in `mosaic.toml` ask for more.** What the compiler can decide is an error then, and a new command, `mosaic audit`, tests the rest and writes a report.
- **No tool can say that a program meets WCAG.** Whether a text says what a picture shows is for a person to judge. So the report says for every criterion whether it was *proved*, *tested* or *has to be looked at*, with the question to answer. It never says "compliant".
- Most of what search engines want is [designed already](websites.md) and waits to be built.

## 1 Where Mosaic stands

Three examples, built for the web and measured once each on 27 December 2026, on a slow server with the network that Lighthouse 12 simulates for a phone. Built with the version before the smaller scripts.

| | `hello` | `todo` | `mail` |
| --- | --- | --- | --- |
| Performance | 100 | 100 | 99 |
| Accessibility | 100 | 98 | 96 |
| Best practices | 96 | 96 | 96 |
| SEO | 90 | 90 | 90 |
| Largest paint, blocked time, shift | 0.8 s, 10 ms, 0 | 0.9 s, 0 ms, 0 | 1.3 s, 100 ms, 0 |
| Sent in all | 1 KiB | 28 KiB | 42 KiB |

axe-core 4.14, with all its rules for A and AA, finds nothing wrong in the first two, light and dark, at 1280 and 320 px. It couldn't judge the contrast of 3 texts in `todo` and 4 in `mail`. Nothing sticks out at 320 px in any of them.

**What was wrong**, by what it costs people. All ten are corrected since 28 December 2026, and the numbers above are from before that. What each correction leaves open is [in the report](../work/local/standards-findings.md).

| | Where | Standard |
| --- | --- | --- |
| Rows with buttons in them are `role=option`, and an option can't have controls inside. Some screen readers don't say that they are there | `RowList` in `mail` | WCAG 4.1.2 |
| A list that can be used has no name, and `mosaic check` says nothing | The same | WCAG 4.1.2 |
| A control says one thing and is called another: `Button(label: "Send") { "Mail it" }`. Who speaks to the computer says "Mail it", and nothing happens. No message | The links with a number in `mail` | WCAG 2.5.3 |
| Something can only be dragged, with no other way. No message | `on drag` | WCAG 2.5.7, new in 2.2 |
| Text with a contrast of 3.03 passes when its color is written out, although it isn't large. The check asks for 3 there, and not for 4.5. Colors of a theme are checked properly | `mosaic_check`, `problems/contrast.rs` | WCAG 1.4.3 |
| `Heading(title, level: 3)` becomes `<h2 aria-level=3>`: the level is a property of the component, and the generator takes `h2` when it doesn't see a number. Screen readers understand it, others read a different outline | `mosaic_js`, `code/view/element.rs` | Good practice |
| A link whose role is worked out while the program runs, such as `role: if to != "" { .link } else { .button }`, becomes `<div role=link href=…>` and not `<a>` when it also has `on click`. Keys and Ctrl with a click work, because the script takes care of them. Search engines follow only `<a>`, and the browser's menu for links doesn't open on it. Where the address is there, `<a>` is right | `mosaic_js`, `Element::new` in `code/view/element.rs` (`role_changes`). `Go` on [the first page of the site in Mosaic](../../site/src/go.mos) | SEO |
| No `<main>` in an app, so nobody can jump to it | All | Good practice |
| A page without an icon makes the browser ask for `/favicon.ico`, which isn't there | All | Best practices |

**What `mosaic check` finds today:** controls, pictures and lists to choose from without a name, controls that are called something else than what is written on them, what can only be dragged, targets below 24 px, controls inside of pictures, a focus that nobody sees, text without contrast, headings that leave out a level, and children that stick out between 320 and 7680 px. `mosaic tree` says the rest of what it knows about what is on the screen, also with text at 200%, less motion, or for fingers.

## 2 Asking for it

```toml
[standards]
wcag = "2.2 AA"      # or "2.1 AA", which some contracts and laws still name
lighthouse = 95      # at least this, in each of the four categories, on each page
```

- With `wcag`, each `access.…` message is an error. An exception needs a reason in the code: `@allow(access.contrast, "The logo, 1.4.3 leaves it out")`. The report lists them all.
- **`mosaic audit`** builds the program and goes through it: every page and every state that a test or `mosaic states` reaches, light and dark, 320 and 1280 px wide, with text at 200%, with less motion, with the keyboard alone. On the web it also asks axe and, if Chrome is there, Lighthouse.
- It ends with a code for CI, and writes `audit.md` for people and `audit.json` for tools: a line for each criterion, with what was done, where, and what is left to look at. Answers of a person stand in the same file, with a name and a date, and count until what they are about has changed.
- For programs that aren't pages the same rules hold: Mosaic has one tree of views for all targets. Only axe and Lighthouse are missing there.
- `mosaic mcp` has the same as a tool, so an agent can correct and ask again.

## 3 WCAG 2.2 AA

WCAG 2.2 has 55 criteria for A and AA together. They fall into three groups:

| | How | Examples |
| --- | --- | --- |
| **Decided by the compiler** | In every state, size and theme, by the checker or the prover | Contrast (1.4.3, 1.4.11), room at 400% (1.4.10), names and roles (4.1.2), label in the name (2.5.3), size of targets (2.5.8), another way than dragging (2.5.7), language of the page (3.1.1) |
| **Tested** | `mosaic audit` runs the program | Everything by keyboard and no trap (2.1.1, 2.1.2), order of the focus (2.4.3), focus not covered (2.4.11), more space between lines, letters, words and paragraphs (1.4.12), text at 200% (1.4.4), errors that are said and explained (3.3.1), what appears on hover (1.4.13), flashes (2.3.1), messages that nobody hears (4.1.3) |
| **Looked at by a person** | The report asks | Whether a text says what the picture shows (1.1.1), captions and descriptions of films (1.2), whether headings fit (2.4.6), whether an error helps (3.3.3), help in the same place (3.2.6), signing in without a puzzle (3.3.8) |

What the language and the library need for it:

- **`RowList` with controls in its rows** becomes a grid, which may have them. That is one decision in the library, and all programs get it.
- **`access.no_label` for lists, tables and trees** that can be used. **`access.other_name`** for a control whose `label` lacks its visible words. **`access.only_drag`**, unless the same change can be made by a click or a key in the same component. **`access.heading_jump`** as a hint.
- **The language of a part**, `lang: "fr"` on any view (3.1.2), if there isn't one yet.
- **The focus isn't covered**: when it moves, the view with it is scrolled out from under bars that stay. The layout knows them.
- **Films** ([video.md](video.md)): captions belong to `Video`, and one that says nothing about them gets the warning `access.captions`. A spoken description (1.2.5) has no place of its own yet; the report asks a person.
- **Fields know what they are for** (1.3.5): built, as cases of `InputKind` for names, addresses and cards.

The list of all 55 with its group is the first thing to write. It belongs into the repository as data, because the report, the messages and the documentation come from it.

## 4 Pages that are found

**Search engines.** [websites.md](websites.md) has the design: `page(title:, description:, picture:, about:)`, structured data, one address for each page, the sitemap, `robots.txt`, other languages, links that are checked. It needs `site` and `page(…)` first, and nothing new. Two messages come with it for programs that name their `site`: a page without a description, and two pages with the same title.

**Answer engines** (GEO) read pages to answer questions with them. There is less to know for sure here, and more that is claimed. What is certain helps everybody else as well:

- **The text is in the HTML.** Many of these readers don't run scripts, as others report. Mosaic writes the first screen into the file unless it depends on something unknown, and the build says so. `mail` is such a case: its page has 225 bytes, because it needs to know what day it is. That is fine for a mail program and wrong for an article, so **on a page with `about:`, or in a program with `lighthouse` or `site`, it is a warning** with the place in the code, and what to do: the unknown part gets a fixed form for the file.
- **A real outline**: headings, lists and tables as such, dates and authors as structured data, answers near their questions with `facts.questions`.
- **The page as Markdown**, with `also:`, and `/llms.txt` with one line in a route. Nobody has shown that engines use it. It costs nothing, and coding agents do read it.
- **Who may read** is the owner's choice: `robots` in `site` names readers that are let in or kept out, by purpose: search, answers, training.

Mosaic promises that a page can be read by all of these. It doesn't promise a place in their results.

## 5 Speed

The numbers above are good because little is sent. To keep them, for large pages too:

- **Pictures** are the largest gap: several sizes, newer formats, and `width` and `height` always. The first that is seen loads first, all below it later. [websites.md 20](websites.md#20-what-waits) names it as the first of what waits.
- **Fonts** that a theme brings: only the letters that are used, and a stand-in with the same widths so that nothing moves.
- **A limit** for the script of a page exists: `--max-script` and `max_script`. `lighthouse` in `mosaic.toml` adds the rest. Lighthouse varies between runs, so `audit` takes the middle one of three.
- **What users have** counts more than a test: LCP below 2.5 s, INP below 200 ms, CLS below 0.1, for three of four visits. A small optional module can send these three numbers to an address of the owner. It is off unless somebody asks for it.

## 6 Steps

| | What | Size | Proof |
| --- | --- | --- | --- |
| 1 | The ten findings of section 1. They are mistakes, not features, and can go with the [repairs](../work/next.md) | small, `RowList` medium | axe finds nothing in any example, and this runs in CI |
| 2 | The 55 criteria as data, the four new messages, `[standards]`. Built: the criteria are in [`wcag.rs`](../../crates/mosaic_check/src/codes/wcag.rs), and `mosaic explain` names them | medium | A program with one mistake for each criterion that the compiler decides |
| 3 | `site`, `page(…)`, the sitemap and structured data, as in websites.md. They are built, and the two messages and the numbers wait | large | SEO 100 for every example, and Google's test for structured data |
| 4 | `mosaic audit` with its report | medium | The report for `mail`, checked by somebody who does this for a living |
| 5 | Pictures in several sizes, letters of fonts | medium | A page with 30 photos: 95 or more on a phone |
| 6 | People who use a screen reader, VoiceOver, NVDA and TalkBack, on the web and in windows | | What they say |

Step 1 comes with the repairs. Steps 2 to 4 belong to the [first release](reach.md#7-what-a-first-release-needs).

## 7 Not known

- How much the prover can decide for text over pictures and gradients. The report has to say "look here" for the rest.
- Which readers of answer engines run scripts, and whether any reads `llms.txt`. To be looked up when step 3 begins, because it changes every few months.
- What laws ask for exactly. In the EU, many products and services have to be accessible since June 2025, and the norm behind that named WCAG 2.1 AA when this was written. Whoever needs a declaration needs a person who signs it.
