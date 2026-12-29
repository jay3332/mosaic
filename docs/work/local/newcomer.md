# Somebody new
Status: ready
Updated: 2026-12-29 19:17 UTC
Paths: the report, docs/guide, skills, crates/mosaic_tools/src/docs, messages of the checker

## Done
Eight of twelve programs, before any correction, with the command of 25 December, 07:29 UTC. The writers only had `mosaic` and its guides.

| Program | Rounds of `check` until no errors | Codes in the first round |
| --- | --- | --- |
| A list that is saved | 2 | `type.not_optional`, `call.unknown_name` |
| A timer | 2 | `type.not_comparable`, `type.unknown_implied` |
| A form with checks | 2 | `component.missing_property` |
| 1,000 rows with a filter | 2 | `type.unknown`, `export.private_type`, `type.unknown_member` |
| A chat | 2 | `async.no_wait`, `type.unknown_implied` |
| The weather from a server | 2 | `name.not_a_value`, `name.duplicate` |
| A small game | 1 | |
| A browser of files for a terminal | 1 | |

All eight were used in a terminal and work. Their 12 tests were written without a command to run them: 11 pass with `mosaic test` of `local/prove-command`, one looks for a `.text_field` where a `SearchField` is a `.search_field`.

What the first four writers met:

1. A `Page` that isn't in a `Scroll` cuts off what doesn't fit, and `check` says nothing (4 of 4).
2. The guides are full of tests, and nothing runs them (4 of 4). `local/test-command` has the command. The skill also named commands that are not there; `translating.md` still has `render` and `prove`.
3. The note of `type.not_comparable` proposes `extend Instant: Comparable`, which is `trait.foreign`.
4. `[none] + list`, where a list has no `+`, says that the type of `none` is missing.
5. `Key` "has no member `key`" and `Date` "has no member `plus`" name nothing else, and mean `is` and `plus_days`.
6. `mosaic docs stopwatch` finds nothing. (Examples that showed something else than what was asked for are corrected since `agents-2`.)

Corrected here:

- The template of `mosaic new` has a `Scroll` around its `Page` (1).
- `mosaic tree --with http=FakeHttp` said that Mosaic is broken when the service has a property without a default, as the `FakeHttp` of the skill has. It says now what is missing.
- `view.find(.text_field, "Search")` says now that there is a view with this label and the role `search_field`. Before, one had to find it in the list of everything.
- `mosaic new app`, `site`, `page`, `button`, and every folder without letters such as `2048` made a package with errors, because the program had the name of something in the template. It is `MyApp` then.

What the fifth to eighth met, tried again with the command of 8d041192:

7. `ListBox(value: "three", autofocus: true)` begins at the first item, and so does `focus.to` to it. Tab goes to the chosen one, as chapter 13 says for groups. The next arrow key then chooses the second item.
8. `mosaic tree` of an app says that the focus can't be seen "at" the `App()` in its window, and not at the view in `App`. `mosaic tree src/main.mos:App` names the right place.
9. `func look(code: int)` is fine, and `look(3)` is `name.not_a_value`: "`look` is a group of tokens". The same with `space` and `font`. That the name is taken should be said where the function is declared.
10. `mosaic docs` finds nothing that helps for `url encode` and `query string` (there is no function for it), `stopwatch`, `game loop`, `home folder` and `command line arguments`. `files.list` doesn't say how to tell a folder from a file.
11. `ErrorNote(on retry => x.reload())`, as in the skill, goes away while it loads, and the focus with it.

From the list above, corrected later by the seventh machine: 1 and 6, and of 10 `stopwatch`, `game loop` and folders (`(await files.list(path)) is .ok`). `url encode` and `query string` come with `Url` and `http.get(query: …)` of `library-4`. The home folder and arguments of the command line don't exist yet (`docs/design/additions.md`, 20). 11 is a question for the library: `user.value` keeps the last result while it loads again, and nothing keeps the last failure.

## How it was tested
On the ninth machine, in folders without the repository. The tests for what is corrected here pass in run 51755654553, whose other failures are those of the shared branch. *Whole* 52589357239 on b0ad8b5a3 passes in 14 of 15 parts. The failure in the last one, `case20` of `workers.rs`, was there before.

## For others
- For `messages-4`, each tried with `mosaic check`: `func late(a: Instant, b: Instant) -> bool = a >= b` should name `a.since(b) >= 0s`; `[none] + Status.cases` for a `List<Status?>` should say that a list has no `+`; `k.key` on a `Key` should name `is`, and `Date(2026, 1, 1).plus(days: 3)` should name `plus_days(3)`.
- For `messages-4`: the case "a link with href" in `habits.txt` has a `Link(to: "/x")` without words. After its certain fix the words are missed, so `certain_fixes_do_no_harm_together` fails.
- For whoever has the skills: 6, 10 and 11, and that a `Page` alone doesn't scroll, at the top.
- For `mosaic_scene`: 7. `first_that_can_focus` could take the stop of the group, as Tab does.
