# Messages of the checker

Status: ready
Updated: 2026-12-24 22:35 UTC
Paths: in `crates/mosaic_check`: `src/suggest`, `src/body`, `src/codes`, `src/kept.rs`, `src/lost.rs` and `src/primitives.rs` (new), `tests/cases`; `crates/mosaic_syntax/src/parser`; `crates/mosaic_tools/src/fix.rs`; the lines about patterns, lambdas, `key`, `layout` and `draw` in `docs/design/language.md`, and the rules of the codes below in chapters 4, 5, 6, 8, 11 and 13 of the specification

**This is the first part: 28, 2, 20, 29, 30, 31, 33, 32, 9, 5 and 7.** Still to come: 6, 21 to 24, 27, 34 to 41, and 9 in the words of section 8 of `additions.md`. The change for 4 is at the end of this file, for whoever works in `src/comps`.

## Done

The numbers are those of [`apps`](apps.md). Each has cases in `crates/mosaic_check/tests/cases` that fail without the change.

| | What happens now | Codes |
| --- | --- | --- |
| 28 | Without a dot, a word is a case only at the top of an arm and after `is`. A name that is called like a case gets a warning, with the dot as its fix. A word that can only be meant as a case, such as `b(c(x))` in an arm, is an error with a certain fix. `language.md`, chapter 5 with its table, and the grammar say the same | `match.missing_dot`, `match.new_name` (warning) |
| 2 | `done / all * 1x` of two `int` says that this is 0% or 100% and nothing in between, and how a share is made. `done / all` alone where a `Ratio` is expected says the same instead of proposing `* 1%` for the whole | `number.whole_share` (warning) |
| 20 | `http.get(url).map_error(…)` gets `(await http.get(url)).map_error(…)`. `mosaic fix` makes a fix once: if the same problem is there again after it, wherever it stands then, it stops | |
| 29 | A change of the item of a loop says that it is a copy, and proposes `xs[i]`. A change of a variable that nothing reads after that gets a warning, with a hint if the variable was a copy | `statement.lost_change` (warning) |
| 30 | A dropped `Result` gets a warning, also if a task with one is only started where one could wait. `let _ = …` is for those who mean it | `statement.lost_error` (warning) |
| 31 | `TextField(value: name)` proposes `bind name`, if there is something to bind, and else a handler that takes the value | |
| 33 | A `watch` that changes what it watches and has an `await` after that gets a warning at the change, with a label at the `await`. A `while running` that asks for the watched state itself is fine, since it ends then | `watch.stops_itself` (warning) |
| 32 | After `=>` in a handler for keys, `if` and `match` are the answer if one of their blocks ends with a `bool`. A block without a `return` that has an answer is an error with a fix, and so is an answer of another type. Statements after `=>` still give no answer, and need none | `function.missing_return`, `type.mismatch` |
| 9 | The warning about the old value of a `var` comes only for lambdas that are kept: `xs.filter(x => x > n)` is quiet, `let f = () => n` isn't. What a function does with its lambda is read from its body | `lambda.stale` (warning) |
| 5 | A `draw` without `paint` and a `layout` without `arrange` say so, and propose it with its parameters and result. If there is one with a similar name, it is proposed to rename that. Other functions in them get the usual warning if nothing uses them | `layout.function` (new), `name.unused` |
| 7 | A size or color that is written out gets the token that has the same value, and a size without one gets the nearest below and above. `raw` comes after that | |

None of the programs in `std/`, `examples/`, `skills/` and `spec/` has a new problem because of this, so there was nothing to correct in them.

## How it was tested

On a container with 4 cores and Linux, while two others were building there. The commands are those of `docs/work/README.md`.

- **All tests** of `mosaic_check`, `mosaic_tools`, `mosaic_cli`, `mosaic_fuzz`, `mosaic_lsp`, `mosaic_prove` and `mosaic_interp`, with the shared branch up to `452ac95`: 12 fail. The same 12 fail in the shared branch at `452ac95` without this task, where I ran them too, and none that passes there:
  - `mosaic_check`: `golden`, only for `style, tokens`; `calls`, `values` and `one_file_is_like_all_files` of `look`
  - `mosaic_tools`: `every_template_is_right`
  - `mosaic_cli`: `new_packages_have_no_problems`
  - `mosaic_fuzz`: `both_forms_of_a_program_do_the_same`, `programs_do_what_is_known_about_them` and `the_parser_agrees_with_the_grammar`
  - `mosaic_lsp`: `views_know_their_arguments`
  - `mosaic_prove`: `certain_steps_can_be_made` and `problems_are_told_in_these_words`
- **After that I took in the shared branch up to `f09562b`** and ran those of `mosaic_check`, `mosaic_tools`, `mosaic_cli` and `mosaic_fuzz` again: the same 9 of these four fail.
- `mosaic_c`, `mosaic_js` and `mosaic_shader` also depend on the checker. I haven't run their tests.
- Clippy with `-D warnings` for `mosaic_check`, `mosaic_fuzz` and `mosaic_tools`: clean. `cargo fmt --check`: clean in the files of this task, see *For others* for the rest.
- In `spec/`: `python3 diagnostics.py --check` is fine, and `python3 build.py --check` was at `db362da`.

## For others

**Whoever works in `src/comps`: number 4.** The change is at the end of this file. It isn't on the branch.

**`additions.md`, section 8.** Its half about `lambda.stale` is mine and comes with the next part. Nobody has the other half yet, point 3 for `effect.hidden`. This has no problems today, and `total` changes a state whenever it is read:

```mosaic
struct Queue { jobs: List<() -> int> = []; mutating func add(job: () -> int) { jobs.push(job) } }
```

with a component that calls `queue.add(() => { n += 1; return n })` and has a `computed total = queue.jobs.map(job => job()).sum()`.

**`crates/mosaic_fuzz`.** In a commit of its own: the tables of mistakes know the new codes, and two comparisons accept the new warnings.

**Language server.** Where a case needs its dot now, completion rightly proposes no bare case any more. It could propose `.m` there.

**Skills.** Nothing there is wrong under the new rules. Two things would help: `.ok()` or `let _ =` for a result that nobody needs, and in `references/input.md` that a block of a handler for keys needs a `return`.

**In the shared branch, not from this task:** the expected output of `style, tokens` in `tests/cases/style.txt` lacks the token `row` of `space`, which came with `75d809c`. I correct that with the next part. `crates/mosaic_check/src/body/here.rs`, `crates/mosaic_check/tests/look.rs`, and in `crates/mosaic_fuzz/src` `compare/theme.rs`, `eval/json.rs`, `make/parts.rs` and `print/mod.rs` aren't formatted.

## The change for number 4

It follows the table in section 8 of `additions.md`:

- The message begins with what to do, and names what remembers something and the component that it is in: "the items of this loop need a `key`, because `TextInput` in `TextField` has a cursor".
- A fix can be a *choice* now. No tool makes one by itself: `mosaic fix --all` leaves it alone, the terminal shows it as "maybe", and editors offer it without preferring it. In the output for machines it has `"certain": false`, as a likely one.
- `item.id` and `item.song.id` are likely fixes, so `--all` makes them. The item itself and the position are choices.
- If the block has a `TextInput`, also one inside of its components, the item itself isn't proposed.
- A whole struct is never proposed.

I tried it on `db362da`, apart from this branch. The golden tests of `mosaic_check` pass with it after `UPDATE=1`: that changes the words in the existing cases with `view.key` in `events.txt`, `state.txt` and `views.txt`, and the fixes in them as the table says. I haven't run the tests of the other crates with it, only built `mosaic_cli` and `mosaic_lsp`, and seen that `mosaic fix --all` adds `key song.id` and leaves the two choices alone.

To take it over, from the root of the repository:

```sh
awk '/^```diff$/{p=1;next} /^```$/{p=0} p' docs/work/local/messages.md | git apply
UPDATE=1 cargo test -p mosaic_check --test golden
```

The cases, for the end of `tests/cases/views.txt`, one for each line of the table:

```text
## a key from the `id` of the item
struct Step { id: int, text: string, done: bool = false }
component A {
  state steps: List<Step> = []
  Column {
    for step in steps { Checkbox(label: step.text, value: step.done, on change => { }) }
    for (i, step) in steps.enumerated() { Checkbox(label: step.text, value: step.done, on change(v) => steps[i].done = v) }
    for pair in steps.enumerated() { Checkbox(label: pair.1.text, value: pair.1.done, on change => { }) }
  }
}
>> view.key 5:5 `for step in steps`: the items of this loop need a `key`, because a view with `enter` in `Checkbox` moves when it comes or goes
>>   fix (likely): use `step.id` to tell the items apart: 5:22 `` -> ` key step.id`
>> view.key 6:5 `for (i, step) in steps.enumerated()`: the items of this loop need a `key`, because a view with `enter` in `Checkbox` moves when it comes or goes
>>   fix (likely): use `step.id` to tell the items apart: 6:40 `` -> ` key step.id`
>> view.key 7:5 `for pair in steps.enumerated()`: the items of this loop need a `key`, because a view with `enter` in `Checkbox` moves when it comes or goes
>>   fix (likely): use `pair.1.id` to tell the items apart: 7:35 `` -> ` key pair.1.id`

## a key from the only field with an `id`
struct Song { id: string, title: string }
struct Entry { song: Song, count: int }
struct Pair { left: Song, right: Song }
component A {
  property entries: List<Entry>
  property pairs: List<Pair>
  Column {
    for entry in entries { TextField(label: "Title", value: entry.song.title, on change => { }) }
    for pair in pairs { TextField(label: "Title", value: pair.left.title, on change => { }) }
  }
}
>> view.key 8:5 `for entry in entries`: the items of this loop need a `key`, because `TextInput` in `TextField` has a cursor
>>   fix (likely): use `entry.song.id` to tell the items apart: 8:25 `` -> ` key entry.song.id`
>> view.key 9:5 `for pair in pairs`: the items of this loop need a `key`, because `TextInput` in `TextField` has a cursor
>>   note: when items can move or go away, give `Pair` an `id`
>>   fix (choice): use the position, if the items keep their places: 9:9 `` -> `(i, `, 9:13 `` -> `)`, 9:22 `` -> `.enumerated() key i`

## items that can be their own key
enum Part { case all; case mine }
component A {
  property names: List<string>
  property parts: List<Part>
  property days: List<Date>
  property rates: List<float>
  Column {
    for name in names { Box(enter: .fade) { name } }
    for part in parts { Tab(part) }
    for day in days { Box(enter: .fade) { "${day.day}" } }
    for name in names { TextField(label: "Name", value: name, on change => { }) }
    for rate in rates { Box(enter: .fade) { "$rate" } }
  }
}
component Tab { property part: Part; state is_open = false; Row(on click => is_open = !is_open) { "${part.name} $is_open" } }
>> view.key 8:5 `for name in names`: the items of this loop need a `key`, because a view with `enter` moves when it comes or goes
>>   fix (choice): use `name`, if no two items are the same: 8:22 `` -> ` key name`
>> view.key 9:5 `for part in parts`: the items of this loop need a `key`, because `Tab` has the state `is_open`
>>   fix (choice): use `part`, if no two items are the same: 9:22 `` -> ` key part`
>> view.key 10:5 `for day in days`: the items of this loop need a `key`, because a view with `enter` moves when it comes or goes
>>   fix (choice): use `day`, if no two items are the same: 10:20 `` -> ` key day`
>> view.key 11:5 `for name in names`: the items of this loop need a `key`, because `TextInput` in `TextField` has a cursor
>>   note: when items can move or go away, write a `key` that stays with its item
>>   fix (choice): use the position, if the items keep their places: 11:9 `` -> `(i, `, 11:13 `` -> `)`, 11:22 `` -> `.enumerated() key i`
>> view.key 12:5 `for rate in rates`: the items of this loop need a `key`, because a view with `enter` moves when it comes or goes
>>   note: when items can move or go away, write a `key` that stays with its item
>>   fix (choice): use the position, if the items keep their places: 12:9 `` -> `(i, `, 12:13 `` -> `)`, 12:22 `` -> `.enumerated() key i`

## a key from the position
struct Step { text: string, done: bool = false }
component A {
  state steps = [Step("Pack")]
  Column {
    for step in steps { Checkbox(label: step.text, value: step.done, on change => { }) }
    for (i, step) in steps.enumerated() { Checkbox(label: step.text, value: step.done, on change(v) => steps[i].done = v) }
    for i in steps { Checkbox(label: i.text, value: i.done, on change => { }) }
  }
}
>> view.key 5:5 `for step in steps`: the items of this loop need a `key`, because a view with `enter` in `Checkbox` moves when it comes or goes
>>   note: when items can move or go away, give `Step` an `id`
>>   fix (choice): use the position, if the items keep their places: 5:9 `` -> `(i, `, 5:13 `` -> `)`, 5:22 `` -> `.enumerated() key i`
>> view.key 6:5 `for (i, step) in steps.enumerated()`: the items of this loop need a `key`, because a view with `enter` in `Checkbox` moves when it comes or goes
>>   note: when items can move or go away, give `Step` an `id`
>>   fix (choice): use the position, if the items keep their places: 6:40 `` -> ` key i`
>> view.key 7:5 `for i in steps`: the items of this loop need a `key`, because a view with `enter` in `Checkbox` moves when it comes or goes
>>   note: when items can move or go away, give `Step` an `id`
>>   fix (choice): use the position, if the items keep their places: 7:9 `` -> `(position, `, 7:10 `` -> `)`, 7:19 `` -> `.enumerated() key position`
```

The change:

```diff
diff --git a/crates/mosaic_base/src/diagnostic.rs b/crates/mosaic_base/src/diagnostic.rs
index 7952194..6e5728e 100644
--- a/crates/mosaic_base/src/diagnostic.rs
+++ b/crates/mosaic_base/src/diagnostic.rs
@@ -51,15 +51,23 @@ pub enum FixStatus {
     Certain,
     /// A guess worth trying.
     Likely,
+    /// One of several ways, which only the author can choose between. No tool applies it by itself.
+    Choice,
 }
 
 impl FixStatus {
+    /// Whether a tool can apply it without asking.
+    pub const fn is_sure(self) -> bool {
+        matches!(self, Self::Proved | Self::Certain)
+    }
+
     /// Lower-case name used in output.
     pub const fn name(self) -> &'static str {
         match self {
             Self::Proved => "proved",
             Self::Certain => "certain",
             Self::Likely => "likely",
+            Self::Choice => "choice",
         }
     }
 }
diff --git a/crates/mosaic_check/src/body/view/block.rs b/crates/mosaic_check/src/body/view/block.rs
index 15f6d47..609967b 100644
--- a/crates/mosaic_check/src/body/view/block.rs
+++ b/crates/mosaic_check/src/body/view/block.rs
@@ -528,6 +528,7 @@ impl<'a> Body<'_, 'a> {
             };
             let is_right = value.is_some();
             let value = value.unwrap_or_else(|| b.error(iter.span));
+            let iter_ty = value.ty;
             let value = b.end_code(value);
             let (comp, outer) = b.here();
             b.inside = Some((comp, body));
@@ -547,6 +548,10 @@ impl<'a> Body<'_, 'a> {
                 b.c.comps[comp].loops.push(Loop {
                     body,
                     head: Span::new(span.file, span.start, iter.span.end),
+                    pattern: pattern.span,
+                    iter: iter.span,
+                    iter_ty,
+                    item_ty: item,
                     names,
                     module: b.env.module,
                 });
diff --git a/crates/mosaic_check/src/comps/mod.rs b/crates/mosaic_check/src/comps/mod.rs
index 8c6f73c..17d9b9e 100644
--- a/crates/mosaic_check/src/comps/mod.rs
+++ b/crates/mosaic_check/src/comps/mod.rs
@@ -203,6 +203,12 @@ pub(crate) struct Loop {
     pub body: BlockId,
     /// Everything before the block.
     pub head: Span,
+    /// The pattern, and what the loop goes through.
+    pub pattern: Span,
+    pub iter: Span,
+    /// The type of what the loop goes through, and of an item.
+    pub iter_ty: TyId,
+    pub item_ty: TyId,
     /// The names in the pattern, with their types.
     pub names: Vec<(Symbol, TyId)>,
     pub module: ModuleId,
diff --git a/crates/mosaic_check/src/comps/rules/keys.rs b/crates/mosaic_check/src/comps/rules/keys.rs
index 0019f37..342e0a3 100644
--- a/crates/mosaic_check/src/comps/rules/keys.rs
+++ b/crates/mosaic_check/src/comps/rules/keys.rs
@@ -1,10 +1,11 @@
 //! Loops over views that remember something, which need a `key`.
 
 use mosaic_abi::{NodeKind, PropId};
-use mosaic_base::{Diagnostic, FixStatus, Symbol};
+use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
 use mosaic_ir::visit::each_expr;
 use mosaic_ir::{
     Attr, BlockId, CellKind, CompId, CompUse, Component, Expr, ExprKind, Node, Program, Rule, Ty,
+    TyId,
 };
 
 use super::walk::{Look, inside, parts};
@@ -15,12 +16,32 @@ use crate::hash::Map;
 use crate::members::Env;
 
 /// What makes the place of a view matter.
-type Memory = Option<String>;
+#[derive(Clone)]
+struct Kept {
+    /// What remembers something: `` `TextInput` ``.
+    who: String,
+    /// The component of the loop's block that it is in, if it isn't that one itself.
+    within: Option<Symbol>,
+    /// `has a cursor`
+    why: String,
+}
+
+type Memory = Option<Kept>;
+
+fn kept(who: impl Into<String>, why: impl Into<String>) -> Memory {
+    Some(Kept {
+        who: who.into(),
+        within: None,
+        why: why.into(),
+    })
+}
 
 /// Which components remember something.
 struct Memories<'p> {
     program: &'p Program,
     comps: Map<CompId, Memory>,
+    /// Only a `TextInput` counts.
+    only_inputs: bool,
 }
 
 /// Whether a value is a `Transition` that starts over again and again, as that of a spinner. It looks the same for every
@@ -43,34 +64,40 @@ fn moves(program: &Program, attrs: &[Attr], rules: &[Rule]) -> Memory {
         PropId::Exit | PropId::Shared => true,
         _ => false,
     })?;
-    Some(match found.prop {
-        PropId::Shared => "a view with `shared`, which moves to its new place".to_string(),
-        prop => format!(
-            "a view with `{}`, which moves when it comes or goes",
-            prop.name()
+    match found.prop {
+        PropId::Shared => kept("a view with `shared`", "moves to its new place"),
+        prop => kept(
+            format!("a view with `{}`", prop.name()),
+            "moves when it comes or goes",
         ),
-    })
+    }
 }
 
 impl Memories<'_> {
     fn node(&mut self, node: &Node) -> Memory {
         match node.kind {
-            NodeKind::TextInput => Some("a `TextInput`, which has a cursor".into()),
-            NodeKind::Scroll => Some("a `Scroll`, which has a position".into()),
-            NodeKind::Layer => Some("a `Layer`, which can be open".into()),
+            NodeKind::TextInput => kept("`TextInput`", "has a cursor"),
+            _ if self.only_inputs => None,
+            NodeKind::Scroll => kept("`Scroll`", "has a position"),
+            NodeKind::Layer => kept("`Layer`", "remembers whether it is open"),
             _ => moves(self.program, &node.attrs, &node.rules),
         }
     }
 
     fn comp_use(&mut self, usage: &CompUse) -> Memory {
         let name = self.program.comps[usage.comp].name;
-        let of = self
-            .comp(usage.comp)
-            .map(|why| format!("`{name}`, which {why}"));
-        of.or_else(|| moves(self.program, &usage.outer, &usage.outer_rules))
+        if let Some(mut found) = self.comp(usage.comp) {
+            // The component that is written in the loop is the one that its author knows.
+            found.within = (found.who != format!("`{name}`")).then_some(name);
+            return Some(found);
+        }
+        if self.only_inputs {
+            return None;
+        }
+        moves(self.program, &usage.outer, &usage.outer_rules)
     }
 
-    /// What a component remembers: `has the state x`.
+    /// What a component or something in it remembers.
     fn comp(&mut self, id: CompId) -> Memory {
         if let Some(known) = self.comps.get(&id) {
             return known.clone();
@@ -85,10 +112,11 @@ impl Memories<'_> {
         });
         let own = own.or_else(|| (!comp.watches.is_empty()).then(|| "has a `watch`".into()));
         let own = own.or_else(|| (!comp.mounts.is_empty()).then(|| "has a `mount`".into()));
+        let own = own.filter(|_| !self.only_inputs);
+        let own = own.and_then(|why| kept(format!("`{}`", comp.name), why));
         let found = own.or_else(|| {
             let blocks: Vec<BlockId> = comp.blocks.indices().collect();
             self.in_blocks(comp, &blocks, false)
-                .map(|what| format!("holds {what}"))
         });
         self.comps.insert(id, found.clone());
         found
@@ -111,7 +139,7 @@ impl Memories<'_> {
             let mut look = Look::new(self.program);
             look.view(&slot.expr);
             if is_here && look.passed {
-                return Some("a view that can be anything, also one with a state".into());
+                return kept("a view that is passed in", "can have a state");
             }
             for usage in &look.comps {
                 if let Some(memory) = self.comp_use(usage) {
@@ -134,79 +162,185 @@ impl Memories<'_> {
     }
 }
 
+/// What tells the items of a loop apart, or could.
+enum Key {
+    /// The `id` of the item or of the only field with one: `item.song.id`.
+    Id(String),
+    /// The item, which is another key when it changes.
+    Item(Symbol),
+    Position,
+}
+
 impl Checker<'_> {
     pub(super) fn keys(&mut self) {
-        let mut found: Vec<(Loop, String)> = Vec::new();
-        let mut memories = Memories {
+        let mut found: Vec<(Loop, Kept, bool)> = Vec::new();
+        let new = |only_inputs| Memories {
             program: &self.program,
             comps: Map::default(),
+            only_inputs,
         };
+        let (mut memories, mut inputs) = (new(false), new(true));
         for (id, info) in self.comps.iter_enumerated() {
             let comp = &self.program.comps[id];
             for of in &info.loops {
                 let blocks = inside(comp, of.body);
                 if let Some(memory) = memories.in_blocks(comp, &blocks, true) {
-                    found.push((of.clone(), memory));
+                    let is_typed_in = inputs.in_blocks(comp, &blocks, true).is_some();
+                    found.push((of.clone(), memory, is_typed_in));
                 }
             }
         }
-        for (of, memory) in found {
-            let mut diagnostic = Diagnostic::error(
+        for (of, memory, is_typed_in) in found {
+            let Kept { who, within, why } = memory;
+            let within = within.map_or(String::new(), |name| format!(" in `{name}`"));
+            let diagnostic = Diagnostic::error(
                 "view.key",
                 of.head,
-                format!("this shows {memory}, and nothing says which item it belongs to"),
+                format!("the items of this loop need a `key`, because {who}{within} {why}"),
             );
-            if let Some(key) = self.key_for(&of) {
-                // With the key, something uses the name.
-                let name = key.split('.').next().unwrap_or_default();
-                let head = of.head;
-                let sources = &self.project.sources;
-                self.diagnostics.retain(|d| {
-                    d.code != "name.unused"
-                        || d.span.file != head.file
-                        || !(head.start..head.end).contains(&d.span.start)
-                        || sources.file(head.file).text[d.span.start as usize..d.span.end as usize]
-                            != *name
-                });
-                diagnostic = diagnostic.fix(
-                    FixStatus::Likely,
-                    format!("use `{key}` to tell the items apart"),
-                    of.head.at_end(),
-                    format!(" key {key}"),
-                );
-            } else {
-                diagnostic =
-                    diagnostic.note("write `key` and something that is different for each item");
-            }
+            let end = of.head.at_end();
+            let diagnostic = match self.key_for(&of, is_typed_in) {
+                Key::Id(key) => {
+                    self.uses_name(&of, key.split('.').next().unwrap_or_default());
+                    let title = format!("use `{key}` to tell the items apart");
+                    diagnostic.fix(FixStatus::Likely, title, end, format!(" key {key}"))
+                }
+                Key::Item(name) => {
+                    self.uses_name(&of, name.as_str());
+                    let title = format!("use `{name}`, if no two items are the same");
+                    diagnostic.fix(FixStatus::Choice, title, end, format!(" key {name}"))
+                }
+                Key::Position => self.by_position(diagnostic, &of),
+            };
             self.report(diagnostic);
         }
     }
 
-    /// What tells items apart: their `id`, or the items themselves.
-    fn key_for(&mut self, of: &Loop) -> Option<String> {
+    /// Takes back that nothing uses a name of a loop, because its key will.
+    fn uses_name(&mut self, of: &Loop, name: &str) {
+        let head = of.head;
+        let text = &self.project.sources.file(head.file).text;
+        self.diagnostics.retain(|d| {
+            d.code != "name.unused"
+                || d.span.file != head.file
+                || !(head.start..head.end).contains(&d.span.start)
+                || text[d.span.start as usize..d.span.end as usize] != *name
+        });
+    }
+
+    /// What tells items apart. A whole struct never does: it is another key after every change.
+    fn key_for(&mut self, of: &Loop, is_typed_in: bool) -> Key {
         let env = Env::module(of.module);
-        let id = Symbol::new("id");
-        for (name, ty) in of.names.iter().filter(|(n, _)| *n != Symbol::EMPTY) {
-            if let mosaic_ir::Ty::Struct(of, args) = self.kind(*ty).clone() {
-                let field = self.program.structs[of]
-                    .fields
-                    .iter()
-                    .find(|f| f.name == id);
-                if let Some(ty) = field.map(|f| f.ty) {
-                    let ty = self.subst(ty, &args, None);
-                    if self.has(ty, Structural::Equatable, &env) {
-                        return Some(format!("{name}.id"));
-                    }
-                }
+        let names = of.names.iter().filter(|(n, _)| *n != Symbol::EMPTY);
+        let names: Vec<(String, TyId)> = names.map(|(n, ty)| (n.to_string(), *ty)).collect();
+        // `for pair in items.enumerated()`
+        let mut values = names.clone();
+        for (name, ty) in &names {
+            if let Ty::Tuple(parts) = self.kind(*ty) {
+                let parts = parts.iter().enumerate();
+                values.extend(parts.map(|(i, ty)| (format!("{name}.{i}"), *ty)));
+            }
+        }
+        let with_id = |c: &mut Self, values: &[(String, TyId)]| {
+            let mut found = values.iter().filter(|(_, ty)| c.has_id(*ty, &env));
+            match (found.next(), found.next()) {
+                (Some((path, _)), None) => Some(format!("{path}.id")),
+                _ => None,
+            }
+        };
+        if let Some(key) = with_id(self, &values) {
+            return Key::Id(key);
+        }
+        for (path, ty) in &values {
+            let fields = self.fields_of(*ty).into_iter();
+            let fields: Vec<_> = fields.map(|(n, ty)| (format!("{path}.{n}"), ty)).collect();
+            if let Some(key) = with_id(self, &fields) {
+                return Key::Id(key);
             }
         }
         // In `(i, item)`, the last one is the item.
-        let (name, ty) = of
-            .names
-            .last()
-            .copied()
-            .filter(|(n, _)| *n != Symbol::EMPTY)?;
-        self.has(ty, Structural::Equatable, &env)
-            .then(|| name.to_string())
+        match of.names.last() {
+            Some((name, ty)) if *name != Symbol::EMPTY && !is_typed_in && self.is_plain(*ty) => {
+                Key::Item(*name)
+            }
+            _ => Key::Position,
+        }
+    }
+
+    fn fields_of(&mut self, ty: TyId) -> Vec<(Symbol, TyId)> {
+        let Ty::Struct(of, args) = self.kind(ty).clone() else {
+            return Vec::new();
+        };
+        let fields = self.program.structs[of].fields.iter();
+        let fields: Vec<(Symbol, TyId)> = fields.map(|f| (f.name, f.ty)).collect();
+        let fields = fields.into_iter();
+        fields
+            .map(|(name, ty)| (name, self.subst(ty, &args, None)))
+            .collect()
+    }
+
+    /// Whether a type is a struct with an `id` that can be compared.
+    fn has_id(&mut self, ty: TyId, env: &Env) -> bool {
+        let fields = self.fields_of(ty);
+        let id = fields.iter().find(|(name, _)| *name == "id");
+        id.is_some_and(|(_, ty)| self.has(*ty, Structural::Equatable, env))
+    }
+
+    /// Whether values of a type stand for something by themselves, such as a name or a day.
+    fn is_plain(&self, ty: TyId) -> bool {
+        match self.kind(self.underlying(ty)) {
+            Ty::Int(_) | Ty::Str | Ty::Char => true,
+            Ty::Enum(id, _) => self.is_plain_enum(*id),
+            Ty::Struct(id, _) => {
+                let of = &self.program.structs[*id];
+                matches!(of.name.as_str(), "Date" | "Time") && self.project.is_std(of.span.file)
+            }
+            _ => false,
+        }
+    }
+
+    /// `for (i, item) in items.enumerated() key i`
+    fn by_position(&mut self, diagnostic: Diagnostic, of: &Loop) -> Diagnostic {
+        let file = &self.project.sources.file(of.head.file).text;
+        let text = |span: Span| &file[span.start as usize..span.end as usize];
+        let edit = |span: Span, text: &str| Edit {
+            span,
+            text: text.into(),
+        };
+        let end = of.head.at_end();
+        let title = "use the position, if the items keep their places";
+        let first = of.names.first().filter(|(name, _)| *name != Symbol::EMPTY);
+        let edits = match first {
+            Some((name, _)) if text(of.iter).ends_with(".enumerated()") && of.names.len() > 1 => {
+                let name = name.to_string();
+                self.uses_name(of, &name);
+                Some(vec![edit(end, &format!(" key {name}"))])
+            }
+            _ if matches!(self.kind(of.iter_ty), Ty::List(_)) => {
+                let is_free = |name: &str| of.names.iter().all(|(n, _)| *n != name);
+                let name = if is_free("i") { "i" } else { "position" };
+                Some(vec![
+                    edit(of.pattern.at_start(), &format!("({name}, ")),
+                    edit(of.pattern.at_end(), ")"),
+                    edit(end, &format!(".enumerated() key {name}")),
+                ])
+            }
+            _ => None,
+        };
+        // In `(i, item)`, the last one is the item.
+        let item = of.names.last().map(|(_, ty)| *ty);
+        let item = item.filter(|_| matches!(self.kind(of.item_ty), Ty::Tuple(_)));
+        let own = match self.kind(item.unwrap_or(of.item_ty)) {
+            Ty::Struct(id, _) if !self.project.is_std(self.program.structs[*id].span.file) => {
+                format!("give `{}` an `id`", self.program.structs[*id].name)
+            }
+            _ => "write a `key` that stays with its item".into(),
+        };
+        let note = format!("when items can move or go away, {own}");
+        let diagnostic = diagnostic.note(note);
+        match edits {
+            Some(edits) => diagnostic.fix_edits(FixStatus::Choice, title, edits),
+            None => diagnostic,
+        }
     }
 }
diff --git a/crates/mosaic_check/tests/golden.rs b/crates/mosaic_check/tests/golden.rs
index b0be6f3..336f66f 100644
--- a/crates/mosaic_check/tests/golden.rs
+++ b/crates/mosaic_check/tests/golden.rs
@@ -90,6 +90,7 @@ fn shown(project: &Project, diagnostics: &[Diagnostic]) -> String {
                 FixStatus::Proved => "proved",
                 FixStatus::Certain => "certain",
                 FixStatus::Likely => "likely",
+                FixStatus::Choice => "choice",
             };
             let edits: Vec<String> = fix
                 .edits
diff --git a/crates/mosaic_lsp/src/actions.rs b/crates/mosaic_lsp/src/actions.rs
index b6f588b..bc51179 100644
--- a/crates/mosaic_lsp/src/actions.rs
+++ b/crates/mosaic_lsp/src/actions.rs
@@ -108,7 +108,7 @@ impl Actions<'_> {
                     continue;
                 };
                 let mut more = vec![("diagnostics", about.clone().into())];
-                if i == 0 && fix.status != FixStatus::Likely {
+                if i == 0 && fix.status.is_sure() {
                     more.push(("isPreferred", true.into()));
                 }
                 self.add(&capital(&fix.title), "quickfix", edit, more);
@@ -143,7 +143,7 @@ impl Actions<'_> {
         let safe = self.own_diagnostics().filter_map(|diagnostic| {
             let fix = diagnostic.fixes.first()?;
             let is_here = fix.edits.iter().all(|edit| edit.span.file == file);
-            (fix.status != FixStatus::Likely && is_here).then_some(&fix.edits)
+            (fix.status.is_sure() && is_here).then_some(&fix.edits)
         });
         let mut all: Vec<&Edit> = Vec::new();
         for edits in safe {
diff --git a/crates/mosaic_tools/src/fix.rs b/crates/mosaic_tools/src/fix.rs
index e648d03..82e3fbc 100644
--- a/crates/mosaic_tools/src/fix.rs
+++ b/crates/mosaic_tools/src/fix.rs
@@ -291,7 +291,7 @@ impl State {
                 };
                 let is_useless =
                     is_known && self.useless.iter().any(|u| u.is(d) && u.title == fix.title);
-                (self.likely || fix.status != FixStatus::Likely)
+                (fix.status.is_sure() || self.likely && fix.status == FixStatus::Likely)
                     && !is_useless
                     && !fix.edits.is_empty()
                     && fix.edits.iter().all(can_edit)
diff --git a/crates/mosaic_tools/src/report/mod.rs b/crates/mosaic_tools/src/report/mod.rs
index 7ac9fe3..1bec327 100644
--- a/crates/mosaic_tools/src/report/mod.rs
+++ b/crates/mosaic_tools/src/report/mod.rs
@@ -115,9 +115,8 @@ pub(crate) fn certain_fix<'a>(
     diagnostic: &'a Diagnostic,
     can_edit: &dyn Fn(FileId) -> bool,
 ) -> Option<&'a Fix> {
-    let is_good = |fix: &&Fix| {
-        fix.status != FixStatus::Likely && fix.edits.iter().all(|edit| can_edit(edit.span.file))
-    };
+    let is_good =
+        |fix: &&Fix| fix.status.is_sure() && fix.edits.iter().all(|edit| can_edit(edit.span.file));
     diagnostic.fixes.iter().find(is_good)
 }
 
@@ -239,7 +238,7 @@ pub fn json(sources: &SourceMap, d: &Diagnostic) -> Json {
             });
             obj! {
                 "title" => fix.title.as_str(),
-                "certain" => fix.status != FixStatus::Likely,
+                "certain" => fix.status.is_sure(),
                 "edits" => Json::Arr(edits.collect()),
             }
         });
diff --git a/crates/mosaic_tools/src/report/snippet.rs b/crates/mosaic_tools/src/report/snippet.rs
index 673516d..39a10a7 100644
--- a/crates/mosaic_tools/src/report/snippet.rs
+++ b/crates/mosaic_tools/src/report/snippet.rs
@@ -86,7 +86,7 @@ pub fn text(sources: &SourceMap, d: &Diagnostic, style: Style) -> String {
 pub fn title(style: Style, fix: &mosaic_base::Fix, is_other: bool) -> String {
     let word = match (is_other, fix.status) {
         (true, _) => style.info("or"),
-        (false, FixStatus::Likely) => style.info("maybe"),
+        (false, FixStatus::Likely | FixStatus::Choice) => style.info("maybe"),
         (false, _) => style.good("fix"),
     };
     format!("{word}: {}", printable(&fix.title))
```
