# WCAG 2.2 AA on request

Status: working
Updated: 2026-12-28 11:35 UTC
Paths: crates/mosaic_check/src/{standards,problems/headings,codes/wcag}.rs, crates/mosaic_check/src/{finish,project}.rs, crates/mosaic_check/src/package/load.rs, crates/mosaic_check/tests/standards.rs, crates/mosaic_package/src/manifest.rs, crates/mosaic_tools/src/explain.rs, crates/mosaic_fuzz/src/mistake/rules_whole.txt, spec chapters 7 and 16, docs, skills

Step 2 of [standards.md](../../design/standards.md#6-steps). On top of `local/standards-findings`, which has three of the four new messages already.

## Done

1. **The 55 criteria** are in `codes/wcag.rs`: number, name, level, whether 2.2 brought it, who decides it and which codes belong to it. `mosaic explain` names them for a code, with `wcag` in its JSON.
2. **`access.heading_jump`**, a warning: a heading of level 3 after one of level 1. It follows the headings through components, `if`, `match` and `for`, and says something only where every way leads to a jump. A `Layer` begins anew. After something that the code doesn't decide, such as a list whose rows come from a function, it starts again. It found two in our own programs by reading, `landing.mos` of the skills and `uptime`, and they are corrected.
3. **`[standards]`** takes `wcag = "2.2 AA"` or `"2.1 AA"`, and `lighthouse` from 1 to 100. Anything else is `package.file`, with a fix where one is likely. With `wcag`, each `access.…` warning is an error, with a note that says why, also in packages that the program uses. Without it, nothing changes.
4. **The proof** is `crates/mosaic_check/tests/standards.rs`: one program with a mistake for each of the nine criteria that the compiler decides. The test fails if the list gets another one without a mistake for it.
5. Specification, guide (chapter 19), `language.md` and the skill about input say so in a few lines.

## How it was tested

Nothing of this has been compiled yet, and none of its tests has run.

The command `mosaic` of an older branch, without these changes, read three things. In the program with the nine mistakes it finds seven, each in the line where the test expects it. The other two codes, `access.other_name` and `access.only_drag`, are newer than that command. The case for `access.heading_jump` has nothing else wrong in it. `landing.mos` and `uptime` have no errors after their headings were corrected.

The expected messages of `access.heading_jump` in `components.txt` are worked out by hand and not by a run.

## Questions

1. The design calls `access.heading_jump` a hint. No code is less than a warning so far, and `@allow` takes only warnings, so it is a warning that says in its text that WCAG doesn't forbid it. With `wcag` it is an error like all `access.…`, as the design says. Should it stay a warning there?
2. `"2.1 AA"` makes the same codes errors as `"2.2 AA"`, because the design says "each". But dragging (2.5.7) and the size of targets (2.5.8) are new in 2.2. Should they stay warnings with 2.1?
3. `layout.overflow` belongs to 1.4.10 and stays a warning, because the design names only `access.…`. The summary of the design says that what the compiler can decide is an error. Should it be one?
4. The design names the group of 27 criteria. I chose for the others, and "a person" where I wasn't sure. Three belong to the library: 1.3.4, 2.5.2 and 2.5.4. Somebody who knows WCAG well should read the list once.
5. `lighthouse` is read and does nothing before `mosaic audit` is there. Should `mosaic check` say so?

## For others

**When this and `local/allow` are joined:** both add a line at the same place in `finish_diagnostics`, `crates/mosaic_check/src/finish.rs`, before the diagnostics are sorted. `self.allow_warnings()` has to come first and `self.raise_for_standards()` after it. In the other order an allowed warning would be an error already, and `@allow` takes only warnings away. Then a test is missing: `@allow(access.contrast, "…")` with `wcag`. `access.no_label` and `access.small_target` are errors without a standard too, so they can't be allowed. The list of exceptions that the design wants in the report can come from `Module.annotations`.
