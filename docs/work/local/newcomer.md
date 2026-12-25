# Somebody new
Status: working
Updated: 2026-12-25 07:46 UTC
Paths: the report, docs/guide, skills, crates/mosaic_tools/src/docs, messages of the checker

## Done
First four of twelve programs, before any correction, with the command of 25 December, 07:29 UTC. The writers only had `mosaic` and its guides.

| Program | Rounds of `check` until no errors | Codes in the first round |
| --- | --- | --- |
| A list that is saved | 2 | `type.not_optional`, `call.unknown_name` |
| A timer | 2 | `type.not_comparable`, `type.unknown_implied` |
| A form with checks | 2 | `component.missing_property` |
| 1,000 rows with a filter | 2 | `type.unknown`, `export.private_type`, `type.unknown_member` |

All four were used in a terminal and work. What the writers met, not checked a second time yet:

1. A `Page` that isn't in a `Scroll` cuts off what doesn't fit, and `check` says nothing (4 of 4).
2. The guides are full of tests, and nothing runs them (4 of 4). `local/test-command` has the command. The skill also names `render`, `try`, `diff`, `prove` and `bench`, which aren't there.
3. The note of `type.not_comparable` proposes `extend Instant: Comparable`, which is `trait.foreign`.
4. `[none] + list`, where a list has no `+`, says that the type of `none` is missing.
5. `Key` "has no member `key`" and `Date` "has no member `plus`" name nothing else, and mean `is` and `plus_days`.
6. `mosaic docs stopwatch` finds nothing, `form` leads to `kernel`, and the examples of `List.insert`, `clock`, `Instant` and `View.key` show something else.

## How it was tested
On the ninth machine, in folders without the repository.
