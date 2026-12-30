//! Tables, lists and trees of the library, whose rows are chosen, sorted, carried and taken away, tooltips, and views of items that are gone
//! in the same turn. Nobody predicts what they do here, as for everything in [`super::scenery`].

use super::Gen;
use super::scenery::{Kind, Scene};

/// All of them, each with whether it is only about sizes.
pub(super) const KINDS: &[Kind] = &[
    (Gen::tabled, false),
    (Gen::tabled, false),
    (Gen::listed, false),
    (Gen::treed, false),
    (Gen::hinted, false),
    (Gen::indexed, false),
    (Gen::indexed, false),
    (Gen::zoomed, true),
];

/// Prints what has the keyboard, by its label.
const FOCUSED: &str = "for role in [Role.table_row, .list_item, .tree_item, .checkbox, .button, .column_header, .text_field] {
  for found in view.find_all(role) { if found.focused { print(\"${role.name} ${found.label}\") } }
}";

/// Keys that lists and tables know.
const KEYS: &[&str] = &[
    ".tab",
    ".tab",
    ".down",
    ".down",
    ".up",
    ".left",
    ".right",
    ".right",
    ".home",
    ".end",
    ".enter",
    ".space",
    ".escape",
    ".page_down",
    ".down, modifiers: Modifiers(shift: true)",
    ".up, modifiers: Modifiers(shift: true)",
    ".tab, modifiers: Modifiers(shift: true)",
    ".down, modifiers: Modifiers(alt: true)",
];

impl Gen {
    fn some_keys(&mut self, count: usize) -> Vec<String> {
        (0..count)
            .map(|_| format!("view.press({})", self.one_of(KEYS)))
            .collect()
    }

    /// A `Table`: with controls in its cells, many rows, rows that can be chosen or carried, and too little room.
    fn tabled(&mut self, name: &str) -> Scene {
        let row = self.type_name();
        let [rows, chosen, table, gone, note, a, b] = [(); 7].map(|()| self.text_name());
        // From 200 on, only those in sight are there, which depends on how high they are.
        let counts = match self.set.measures {
            true => &[0, 1, 3, 5, 5, 8, 30, 200, 201, 230][..],
            false => &[0, 1, 3, 5, 5, 8, 30],
        };
        let count = *self.rng.pick(counts);
        let mut args = Vec::new();
        for (percent, arg) in [
            (
                50,
                format!("on select(it) => print(\"{table} select ${{it.id}}\")"),
            ),
            (
                50,
                format!(
                    "chosen: {chosen}, on chosen_change(all) {{ print(\"{chosen} ${{all.count}}\"); {chosen} = all }}"
                ),
            ),
            (
                30,
                format!(
                    "on move(it, before) {{ print(\"${{it.id}} to ${{before?.id ?? \"the end\"}}\"); {rows}.place(it, before: before, by: r => r.id) }}"
                ),
            ),
            (25, format!("sorted_by: \"{a}\"")),
            (15, "descending: true".to_owned()),
            (
                30,
                "on sort(column, down, _) => print(\"sort $column $down\")".into(),
            ),
            (30, "row: it => ListRow(it.name)".into()),
            (30, format!("empty: Text(\"{table} is empty\")")),
        ] {
            if self.chance(percent) {
                args.push(arg);
            }
        }
        let args: String = args.iter().map(|arg| format!("\n        {arg},")).collect();
        let cell = match self.rng.below(3) {
            0 => String::new(),
            1 => format!(
                "\n          TableColumn(\"{note}\", text: r => {note}[r.id] ?? \"\", view: r => TextInput({note}[r.id] ?? \"\", label: \"{note} ${{r.id}}\", on change(text) => {note}[r.id] = text)),"
            ),
            _ => format!(
                "\n          TableColumn(\"{note}\", text: _ => \"\", view: r => Row {{\n            Button(on click => print(\"{note} ${{r.id}}\")) {{ \"{note} ${{r.id}}\" }}\n            \
                 Button(on click => {rows} = {rows}.filter(o => o.id != r.id)) {{ \"{gone} ${{r.id}}\" }}\n          }}),"
            ),
        };
        let height = self.length(30, 90);
        let change = self.one_of(&[
            "ROWS.reversed()",
            "ROWS.drop(1)",
            "ROWS.take(2)",
            "ROWS.filter(r => r.age % 2 == 0)",
        ]);
        let items = vec![
            format!("struct {row} {{ id: string, name: string, age: int }}"),
            format!(
                "component {name} {{\n  state {rows} = (1..{count}).map(n => {row}(\"r$n\", \"{table} ${{n * 7 % 10}}\", age: n * 3 % 7))\n  \
                 state {chosen}: Set<string> = [\"r2\"]\n  state {note}: Map<string, string> = [:]\n  Column {{\n    \
                 Button(on click => {rows} = {}) {{ \"{rows}\" }}\n    \
                 Scroll(id: \"{table}_scroll\", height: {height}) {{\n      Table(\n        label: \"{table}\",\n        rows: {rows},\n        key: r => r.id,\n        \
                 columns: [\n          TableColumn(\"{a}\", text: r => r.name, order: (x, y) => x.name.compare(y.name)),\n          \
                 TableColumn(\"{b}\", text: r => \"${{r.age}}\", align: .end, width: 60px, order: (x, y) => x.age.compare(y.age), descending: true),{cell}\n        ],{args}\n      )\n    }}\n    \
                 Text(\"${{{rows}.count}} ${{{chosen}.to_list().sorted().take(4).join(\" \")}} ${{{note}.count}}\", id: \"{rows}\")\n  }}\n}}",
                change.replace("ROWS", &rows)
            ),
        ];
        let mut all = self.some_keys(10);
        for title in [&a, &b] {
            all.push(format!("if view.has(.column_header, \"{title}\") {{ view.find(.column_header, \"{title}\").click() }}"));
        }
        // Without sizes nobody knows what is in the middle of a row, so what a click there hits.
        let clicked = if self.set.measures {
            "table_row"
        } else {
            "checkbox"
        };
        for role in [clicked, "checkbox"] {
            let at = self.rng.below(4);
            all.push(format!(
                "if view.find_all(.{role}).count > {at} {{ view.find_all(.{role})[{at}].click() }}"
            ));
        }
        all.push(format!(
            "if view.has(.button, \"{rows}\") {{ view.find(.button, \"{rows}\").click() }}"
        ));
        all.push(format!(
            "if view.has(.button, \"{gone} r2\") {{ view.find(.button, \"{gone} r2\").click() }}"
        ));
        all.push("view.shortcut(\"a\")".into());
        all.push("view.type(\"x\")".into());
        if self.set.measures {
            all.push(format!(
                "view.by_id(\"{table}_scroll\").scroll(by: Point(0px, {}px))",
                40 * self.rng.range(-5, 60)
            ));
            all.push(self.sizes());
        }
        let mut steps = vec![format!(
            "if view.has(.button, \"{rows}\") {{ view.find(.button, \"{rows}\").focus() }}"
        )];
        steps.push("view.press(.tab)".into());
        steps.extend(self.steps(
            5,
            14,
            &all,
            &format!("print(view.by_id(\"{rows}\").text)\n{FOCUSED}"),
        ));
        Scene {
            items,
            steps,
            ..Scene::default()
        }
    }

    /// A `RowList` in which several rows can be chosen, and whose items change.
    fn listed(&mut self, name: &str) -> Scene {
        let [list, chosen, picks, less, more] = [(); 5].map(|()| self.text_name());
        let count = self.rng.below(7);
        let select = match self.chance(50) {
            true => format!(
                "\n      name: n => \"{list} $n\",\n      on select(n) => print(\"{list} select $n\"),"
            ),
            false => String::new(),
        };
        let button = match self.chance(40) {
            true => {
                format!(" {{ Button(on click => print(\"{picks} $n\")) {{ \"{picks} $n\" }} }}")
            }
            false => String::new(),
        };
        let items = vec![format!(
            "component {name} {{\n  state {list} = (1..{count}).map(n => n)\n  state {chosen}: Set<string> = [\"2\", \"99\"]\n  Column {{\n    \
             RowList(\n      label: \"{list}\",\n      items: {list},\n      key: n => \"$n\",\n      row: n => ListRow(\"{list} $n\"){button},\n      chosen: {chosen},\n      \
             on chosen_change(all) {{\n        print(\"{chosen} ${{all.to_list().sorted().join(\" \")}}\")\n        {chosen} = all\n      }},\n      \
             empty: Text(\"{list} is empty\"),{select}\n    )\n    \
             Button(on click => {list} = {list}.drop(1)) {{ \"{less}\" }}\n    \
             Button(on click => {list} = {list}.concat([{list}.count + 10]).reversed()) {{ \"{more}\" }}\n  }}\n}}"
        )];
        let mut all = self.some_keys(9);
        let clicked = match self.set.measures {
            true => ["checkbox", "checkbox", "list_item", "table_row"],
            false => ["checkbox"; 4],
        };
        for role in clicked {
            let at = self.rng.below(3);
            all.push(format!(
                "if view.find_all(.{role}).count > {at} {{ view.find_all(.{role})[{at}].click() }}"
            ));
        }
        for label in [&less, &more] {
            all.push(format!(
                "if view.has(.button, \"{label}\") {{ view.find(.button, \"{label}\").click() }}"
            ));
        }
        all.push("view.shortcut(\"a\")".into());
        let mut steps = vec!["view.press(.tab)".to_owned()];
        steps.extend(self.steps(5, 12, &all, FOCUSED));
        steps.push("print(view.text)".into());
        Scene {
            items,
            steps,
            ..Scene::default()
        }
    }

    /// A `Tree` whose items are opened, chosen and moved.
    fn treed(&mut self, name: &str) -> Scene {
        let [tree, chosen, more, a, b, c, d] = [(); 7].map(|()| self.text_name());
        let mut args = Vec::new();
        for (percent, arg) in [
            (
                50,
                format!(
                    "chosen: {chosen}, on chosen_change(all) {{ print(\"{chosen} ${{all.to_list().sorted().join(\" \")}}\"); {chosen} = all }}"
                ),
            ),
            (
                40,
                "on move(id, into, before) => print(\"move $id ${into ?? \"-\"} ${before ?? \"-\"}\")".into(),
            ),
            (50, format!("open: [\"{a}\"]")),
        ] {
            if self.chance(percent) {
                args.push(arg);
            }
        }
        let args: String = args.iter().map(|arg| format!("\n      {arg},")).collect();
        let item =
            |id: &str, inside: &str| format!("TreeItem(id: \"{id}\", title: \"{id}\"{inside})");
        let items = vec![format!(
            "component {name} {{\n  state {chosen}: Set<string> = []\n  state {more} = false\n  Column {{\n    Tree(\n      label: \"{tree}\",\n      items: [\n        \
             {},\n        {},\n      ].concat(if {more} {{ [{}] }} else {{ [] }}),\n      on select(id) => print(\"{tree} $id\"),{args}\n    )\n    \
             Button(on click => {more} = !{more}) {{ \"{more}\" }}\n  }}\n}}",
            item(
                &a,
                &format!(
                    ", children: [{}, {}]",
                    item(&b, ""),
                    item(
                        &c,
                        &format!(", children: [{}]", item(&format!("{c} in"), ""))
                    )
                )
            ),
            item(&d, ""),
            item(&format!("{d} more"), ""),
        )];
        let mut all = self.some_keys(9);
        for id in [&a, &a, &b, &c, &d] {
            all.push(format!(
                "if view.has(.tree_item, \"{id}\") {{ view.find(.tree_item, \"{id}\").click() }}"
            ));
            all.push(format!(
                "if view.has(.tree_item, \"{id}\") {{ view.find(.tree_item, \"{id}\").focus() }}"
            ));
        }
        all.push(format!(
            "if view.has(.button, \"{more}\") {{ view.find(.button, \"{more}\").click() }}"
        ));
        all.push("view.shortcut(\"a\")".into());
        all.push("view.type(\"b\")".into());
        let mut steps = vec!["view.press(.tab)".to_owned()];
        steps.extend(self.steps(5, 12, &all, FOCUSED));
        steps.push("print(view.text)".into());
        Scene {
            items,
            steps,
            ..Scene::default()
        }
    }

    /// Tooltips, which come when the pointer stays for a while or the keyboard goes there, of buttons that go away or are disabled.
    fn hinted(&mut self, name: &str) -> Scene {
        let [first, second, off, there, word] = [(); 5].map(|()| self.text_name());
        let keys = self.one_of(&["", ", keys: Shortcut(\"j\")", ", keys: Shortcut.key(.f8)"]);
        let items = vec![format!(
            "component {name} {{\n  state {off} = false\n  state {there} = true\n  state {word} = 0\n  Column {{\n    Row {{\n      \
             IconButton(icon: .check, label: \"{first} ${word}\", disabled: {off}, on click => {word} += 1)\n      \
             if {there} {{ Box(id: \"{second}\", focusable: true, width: 60px, height: 24px) {{ Tooltip(\"{second} ${word}\"{keys}) }} }}\n    }}\n    \
             Box(height: 40px, id: \"{there}_none\")\n    \
             Button(on click => {off} = !{off}) {{ \"{off}\" }}\n    Button(on click => {there} = !{there}) {{ \"{there}\" }}\n  }}\n}}"
        )];
        let mut all: Vec<String> = [&off, &there]
            .map(|label| format!("view.find(.button, \"{label}\").click()"))
            .into();
        for does in ["hover", "hover", "focus", "click"] {
            let on = match does {
                "focus" => format!("!{off}_box.disabled"),
                _ => "true".to_owned(),
            };
            all.push(format!(
                "for {off}_box in view.find_all(.button).filter(b => b.label.starts_with(\"{first}\")) {{ if {on} {{ {off}_box.{does}() }} }}"
            ));
        }
        let is_there = format!("view.text.contains(\"{there}\")");
        all.push(format!(
            "if {is_there} {{ view.by_id(\"{there}_none\").hover() }}"
        ));
        for time in [50, 400, 700, 2000] {
            all.push(format!("clock.advance({time}ms)"));
        }
        all.extend(
            [
                "view.press(.tab)",
                "view.press(.tab)",
                "view.press(.escape)",
            ]
            .map(str::to_owned),
        );
        let mut steps = self.steps(5, 14, &all, "print(view.text.lines().join(\" | \"))");
        steps.push("print(view.spoken.join(\" | \"))".into());
        Scene {
            items,
            steps,
            ..Scene::default()
        }
    }

    /// Views, watches and computed values that read an item by its place, while the item goes away in the same turn as they do.
    fn indexed(&mut self, name: &str) -> Scene {
        let (line, loaded) = (self.type_name(), self.type_name());
        let [list, at, part, less, more] = [(); 5].map(|()| self.text_name());
        let own = self.one_of(&[
            "watch PART { print(\"AT $PART\") }",
            "computed twice = PART * 2\n  watch twice { print(\"AT $twice\") }",
            "computed twice = PART * 2\n  mount { print(\"AT $twice\") }",
            "state first = PART\n  watch PART + first { print(\"AT ${PART + first}\") }",
            "async computed later = LIST_slowly(PART)\n  watch later { if let .ready(n) = later { print(\"AT $n\") } }",
        ]);
        let own = own
            .replace("PART", &part)
            .replace("AT", &at)
            .replace("LIST", &list);
        let shown = self.one_of(&[
            "Text(\"$PART\")",
            "let half = 100 / PART\n  Text(\"$half\")",
            "if PART > 2 { Text(\"$PART\") } else { Box(width: PART * 1px) }",
            "Button(on click => print(\"$PART\")) { \"${PART + 1}\" }",
        ]);
        let shown = shown.replace("PART", &part);
        let by = match self.rng.below(3) {
            0 => format!("for i in 0..<{list}.count {{ {line}({list}[i]) }}"),
            1 => format!(
                "for i in 0..<{list}.count key i {{\n      let one = {list}[i]\n      {line}(one + {list}[i])\n    }}"
            ),
            _ => format!(
                "if {at} < {list}.count {{ {line}({list}[{at}]) }}\n    if {list}.count > 2 {{ Text(\"last ${{{list}[2]}}\") }}"
            ),
        };
        let watched = match self.chance(40) {
            true => {
                format!("\n    if {at} < {list}.count {{ {loaded}(read: () => {list}[{at}]) }}")
            }
            false => String::new(),
        };
        let items = vec![
            format!("async func {list}_slowly(n: int) -> int needs {{}} {{ return n * 10 }}"),
            format!("component {line} {{\n  property {part}: int\n  {own}\n  {shown}\n}}"),
            format!(
                "component {loaded} {{\n  property read: () -> int\n  computed now = read()\n  watch now {{ print(\"{loaded} $now\") }}\n  Text(\"${{read()}} $now\")\n}}"
            ),
            format!(
                "component {name} {{\n  state {list} = [3, 1, 2, 4]\n  state {at} = {}\n  Column {{\n    {by}{watched}\n    \
                 Button(on click => {list} = {list}.drop({})) {{ \"{less}\" }}\n    \
                 Button(on click {{ {list}.push({list}.count + 5); {at} = {list}.count - 1 }}) {{ \"{more}\" }}\n    \
                 Button(on click {{ {list} = []; {at} = 0 }}) {{ \"{list}\" }}\n  }}\n}}",
                self.rng.below(4),
                self.rng.below(3) + 1,
            ),
        ];
        let all = [&less, &less, &more, &list]
            .map(|label| format!("view.find(.button, \"{label}\").click()"));
        let steps = self.steps(3, 9, &all, "print(view.text.lines().join(\" | \"))");
        Scene {
            items,
            steps,
            ..Scene::default()
        }
    }

    /// Something that two fingers, the wheel, keys and buttons enlarge.
    fn zoomed(&mut self, name: &str) -> Scene {
        let [says, inside, tap] = [(); 3].map(|()| self.text_name());
        let most = self.one_of(&["8", "1.5", "3"]);
        let buttons = self.chance(60);
        let height = 100 + 20 * self.rng.below(8);
        // The library's own place for this, or the gesture alone.
        let is_ready = self.chance(60);
        let view = match is_ready {
            true => format!(
                "Zoomable(label: \"{name}\", height: {height}px, buttons: {buttons}, most: {most}, on change(now) => zoom = now) {{\n      \
                 Box(id: \"{inside}\", size: 100%) {{ Button(on click => print(\"{tap}\")) {{ \"{tap}\" }} }}\n    }}"
            ),
            false => format!(
                "Box(id: \"{inside}\", width: .fill, height: {height}px, clip: true, \
                 use Pinch(wheel_zooms: {buttons}, on change(p) => zoom = zoom.after(p, most: {most}), on twice(at) => zoom = zoom.by(2, at: at))) {{\n      \
                 Button(on click => print(\"{tap}\")) {{ \"{tap}\" }}\n    }}"
            ),
        };
        let items = vec![
            format!(
                "import std.ui.{{Zoom, {}}}",
                if is_ready { "Zoomable" } else { "Pinch" }
            ),
            format!(
                "component {name} {{\n  state zoom = Zoom()\n  computed {says} = \
                 [zoom.times * 100, zoom.offset.x / 1px, zoom.offset.y / 1px].map(x => \"${{int(x.round())}}\").join(\" \")\n  \
                 Column(width: {}px) {{\n    {view}\n    Text({says}, id: \"{says}\")\n  }}\n}}",
                200 + 10 * self.rng.below(11)
            ),
        ];
        let (x, y) = (self.rng.range(-60, 60), self.rng.range(-60, 60));
        let mut all: Vec<String> = [
            "pinch(2)".into(),
            "pinch(1.5)".into(),
            "pinch(0.5)".into(),
            format!("drag(by: Point({x}px, {y}px))"),
            format!("pull({y}px)"),
            format!("scroll(Point(0px, {y}px))"),
            format!("scroll(Point(0px, {x}px), Modifiers(control: true))"),
        ]
        .map(|does: String| format!("view.by_id(\"{inside}\").{does}"))
        .into();
        for label in ["Zoom in", "Zoom out", &tap] {
            all.push(format!(
                "if view.has(.button, \"{label}\") {{ view.find(.button, \"{label}\").focus() }}"
            ));
        }
        for key in [".left", ".right", ".up", ".down", ".enter"] {
            all.push(format!("view.press({key})"));
        }
        for text in ["+", "-", "0"] {
            all.push(format!("view.press_text(\"{text}\")"));
        }
        let after = format!("print(view.by_id(\"{says}\").text)");
        Scene {
            items,
            steps: self.steps(4, 14, &all, &after),
            ..Scene::default()
        }
    }
}
