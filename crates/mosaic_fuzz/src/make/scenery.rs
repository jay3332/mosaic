//! Parts of a program whose behavior this crate doesn't know: layout, styles, themes, motion,
//! layers, focus, keys, gestures, lazy lists and sizes.
//!
//! Each is a component of its own with random numbers, words and arguments, and steps for the
//! script that use it and print what is observable. What depends on fonts or is left open by the
//! specification isn't printed. Programs with such a part have no prediction, so the parts of
//! Mosaic are compared with each other only.

use super::Gen;
use crate::ui::Action;

/// A component as text, and what a test does with it.
struct Scene {
    /// Declarations: the component, and what it needs.
    items: Vec<String>,
    /// Statements of the test. They can use `view`, `clock` and `corners(…)`.
    steps: Vec<String>,
}

const SPACES: &[&str] = &[
    "space.xs", "space.sm", "space.md", "space.lg", "raw 4px", "raw 12px", "0px",
];
const COLORS: &[&str] = &[
    "color.accent",
    "color.danger",
    "color.success",
    "color.surface_sunken",
    "raw #336699",
    ".clear",
];

/// The function of the module that writes a box, in quarters of a px, so that small differences of
/// rounding aren't seen.
pub(super) const CORNERS: &str = "func corners(r: Rect) -> string =
  \"${(r.x / 0.25px).round()} ${(r.y / 0.25px).round()} ${(r.width / 0.25px).round()} ${(r.height / 0.25px).round()}\"";

impl Gen {
    fn one_of(&mut self, all: &[&'static str]) -> &'static str {
        self.rng.pick::<&str>(all)
    }

    /// A whole number of steps of 4, as a length.
    fn length(&mut self, from: usize, to: usize) -> String {
        format!("{}px", 4 * (from + self.rng.below(to - from + 1)))
    }

    fn text_name(&mut self) -> String {
        let id = self.name();
        self.p.name(id).to_string()
    }

    fn type_name(&mut self) -> String {
        let id = self.upper_name();
        self.p.name(id).to_string()
    }

    /// Adds parts to a program, and their steps to its script. The result is the calls for the root
    /// view of the app.
    pub(super) fn add_scenes(&mut self, count: usize) -> (Vec<String>, Vec<String>, Vec<Action>) {
        /// Each with whether it is only about sizes.
        type Kind = (fn(&mut Gen, &str) -> Scene, bool);
        const KINDS: &[Kind] = &[
            (Gen::boxes, true),
            (Gen::boxes, true),
            (Gen::own_layout, true),
            (Gen::sized, true),
            (Gen::styled, false),
            (Gen::moving, false),
            (Gen::layered, false),
            (Gen::focused, false),
            (Gen::keyed_view, false),
            (Gen::pasted, false),
            (Gen::gesture, false),
            (Gen::scrolled, true),
            (Gen::pulled, false),
            (Gen::dragged, false),
            (Gen::spans, false),
        ];
        let kinds: Vec<_> = (KINDS.iter())
            .filter(|(_, is_measured)| self.set.measures || !is_measured)
            .map(|(kind, _)| *kind)
            .collect();
        let (mut items, mut calls, mut steps) = (vec![CORNERS.to_string()], Vec::new(), Vec::new());
        for _ in 0..count {
            let name = self.type_name();
            let kind = *self.rng.pick(&kinds);
            let scene = kind(self, &name);
            items.extend(scene.items);
            calls.push(format!("{name}()"));
            steps.extend(scene.steps.into_iter().map(|step| Action::Raw(step.into())));
        }
        (items, calls, steps)
    }

    fn look(&mut self) -> String {
        let mut all = vec![format!("background: {}", self.one_of(COLORS))];
        if self.chance(25) {
            all.push(format!(
                "radius: {}",
                self.one_of(&["radius.md", "raw 3px", "raw Corners.top(8px)"])
            ));
        }
        if self.chance(20) {
            all.push(format!(
                "border: {}",
                self.one_of(&["color.line", "Border(color.line, 2px)", ".off"])
            ));
        }
        if self.chance(10) {
            all.push(format!("opacity: {}%", self.rng.below(5) * 25));
        }
        if self.chance(10) {
            all.push(format!("z: {}", self.rng.range(-2, 3)));
        }
        if self.chance(10) {
            all.push(format!(
                "offset_{}: {}",
                self.one_of(&["x", "y"]),
                self.length(0, 5)
            ));
        }
        all.join(", ")
    }

    /// A width or height for a view in another one.
    fn extent(&mut self) -> String {
        match self.rng.below(8) {
            0 => ".fill".into(),
            1 => format!("{}fr", self.rng.below(3) + 1),
            2 => format!("{}%", (self.rng.below(4) + 1) * 25),
            3 => ".hug".into(),
            _ => self.length(2, 30),
        }
    }

    fn limits(&mut self) -> Vec<String> {
        let mut all = Vec::new();
        for side in ["width", "height"] {
            if self.chance(70) {
                all.push(format!("{side}: {}", self.extent()));
            }
            if self.chance(12) {
                all.push(format!("min_{side}: {}", self.length(1, 20)));
            }
            if self.chance(12) {
                all.push(format!("max_{side}: {}", self.length(5, 40)));
            }
        }
        if self.chance(15) {
            all.push(format!(
                "align_self: {}",
                self.one_of(&[".start", ".center", ".end", ".stretch"])
            ));
        }
        if self.chance(8) {
            all.push(format!("aspect: {}.0", self.rng.below(3) + 1));
        }
        if self.chance(8) {
            let span = self.one_of(&["column_span: .all", "column_span: 2", "row_span: 2"]);
            all.push(span.into());
        }
        all
    }

    /// Views without text, each with an `id`, that are laid out in all ways.
    fn tree(&mut self, depth: usize, ids: &mut Vec<String>) -> String {
        let id = self.text_name();
        let mut args = vec![format!("id: \"{id}\"")];
        args.extend(self.limits());
        args.push(self.look());
        ids.push(id);
        if depth == 0 || self.chance(25) {
            return format!("Box({})", args.join(", "));
        }
        if self.chance(35) {
            let side = self.one_of(&["pad", "pad_x", "pad_top", "pad_end"]);
            args.push(format!("{side}: {}", self.one_of(SPACES)));
        }
        let name = self.one_of(&[
            "Row", "Row", "Column", "Column", "Box", "Grid", "Grid", "Flow", "Scroll",
        ]);
        if !matches!(name, "Box" | "Scroll") && self.chance(60) {
            args.push(format!("gap: {}", self.one_of(SPACES)));
        }
        if name != "Scroll" && self.chance(50) {
            args.push(format!(
                "align: {}",
                self.one_of(&[".start", ".center", ".end", ".stretch"])
            ));
        }
        if matches!(name, "Row" | "Column" | "Flow") && self.chance(40) {
            args.push(format!(
                "justify: {}",
                self.one_of(&[
                    ".start", ".center", ".end", ".between", ".around", ".evenly"
                ])
            ));
        }
        let mut is_open = false;
        if name == "Grid" {
            let columns = match self.rng.below(5) {
                0 => format!("{}", self.rng.below(3) + 1),
                1..=3 => {
                    let most = self.one_of(&["", ", most: 2", ", most: 0"]);
                    let case = self.one_of(&["fit", "fill"]);
                    format!(".{case}(min: {}{most})", self.length(5, 30))
                }
                _ => format!("[{}, {}]", self.extent(), self.length(5, 20)),
            };
            is_open = columns.starts_with('.');
            args.push(format!("columns: {columns}"));
            if self.chance(80) {
                args.push(format!("rows: [{}, {}]", self.extent(), self.extent()));
            }
        }
        if name == "Scroll" {
            args.push(format!(
                "axis: {}",
                self.one_of(&[".vertical", ".horizontal", ".both"])
            ));
        }
        let count = self.rng.below(4) + 1;
        let mut children: Vec<String> = (0..count).map(|_| self.tree(depth - 1, ids)).collect();
        // Nobody knows how many columns such a grid has.
        for child in children.iter_mut().filter(|_| is_open) {
            let own = child.find(" {").unwrap_or(child.len());
            let args = child[..own].replace("column_span: 2", "column_span: .all");
            child.replace_range(..own, &args);
        }
        format!("{name}({}) {{ {} }}", args.join(", "), children.join("; "))
    }

    /// Statements that print where views are, if that can be asked.
    fn places(&self, ids: &[String]) -> Vec<String> {
        (ids.iter().filter(|_| self.set.measures))
            .map(|id| format!("print(\"{id} ${{corners(view.by_id(\"{id}\").bounds)}}\")"))
            .collect()
    }

    fn sizes(&mut self) -> String {
        let (width, height) = (
            self.rng.below(12) * 100 + 200,
            self.rng.below(6) * 100 + 300,
        );
        format!("view.resize({width}px, {height}px)")
    }

    /// Layout: views in views, at several sizes of the window.
    fn boxes(&mut self, name: &str) -> Scene {
        let mut ids = Vec::new();
        let root = self.tree(2, &mut ids);
        let mut steps = self.places(&ids);
        if self.chance(70) {
            steps.push(self.sizes());
            steps.extend(self.places(&ids));
        }
        Scene {
            items: vec![format!("component {name} {{\n  {root}\n}}")],
            steps,
        }
    }

    /// A `layout` of the program.
    fn own_layout(&mut self, name: &str) -> Scene {
        let layout = self.type_name();
        let body = self.one_of(&[
            "var x = 0px\n    var high = 0px\n    for child in children {\n      child.place(x: x, y: step, width: child.natural_width)\n      x += child.width + step\n      high = max(high, child.height)\n    }\n    \
             return Size(max(x - step, 0px), high)",
            "let width = if limits.width == px.unlimited { 300px } else { limits.width }\n    var y = 0px\n    \
             for i in 0..<children.count {\n      children[i].place(x: step * i, y: y, width: width / (i + 1), height: 24px)\n      \
             y += children[i].height + step\n    }\n    return Size(width, y)",
            "var size = Size.zero\n    for child in children {\n      let one = child.measure()\n      \
             child.place(x: step, y: step)\n      size = Size(max(size.width, one.width + step), max(size.height, one.height + step))\n    \
             }\n    return size",
        ]);
        let mut ids = Vec::new();
        let id = self.text_name();
        let children: Vec<String> = (0..self.rng.below(4) + 1)
            .map(|_| self.tree(1, &mut ids))
            .collect();
        let args = format!("step: {}, id: \"{id}\"", self.length(0, 5));
        ids.push(id);
        let items = vec![
            format!(
                "layout {layout}(step: px) {{\n  func arrange(children: Children, limits: Limits) -> Size {{\n    {body}\n  }}\n}}"
            ),
            format!(
                "component {name} {{\n  {layout}({args}) {{\n    {}\n  }}\n}}",
                children.join("\n    ")
            ),
        ];
        let mut steps = self.places(&ids);
        steps.push(self.sizes());
        steps.extend(self.places(&ids));
        Scene { items, steps }
    }

    /// What depends on `self.width`: branches, a watch, a computed value and a rule.
    fn sized(&mut self, name: &str) -> Scene {
        let (wide, column) = (self.length(60, 200), self.length(10, 60));
        let [id, count, inner] = [self.text_name(), self.text_name(), self.text_name()];
        let part = self.type_name();
        let items = vec![
            format!(
                "component {part} {{\n  property {inner}: int\n  mount {{ print(\"{inner} ${inner}\") }}\n  \
                 Box(id: \"{id}${inner}\", height: {}, {})\n}}",
                self.length(2, 10),
                self.look()
            ),
            format!(
                "component {name} {{\n  computed {count} = max(int((self.width / {column}).floor()), 1)\n  \
                 watch {count} {{ print(\"{count} ${count}\") }}\n  \
                 Column(width: .fill, gap: {}, when self.width < {wide} {{ set pad = space.sm }}) {{\n    \
                 if self.width >= {wide} {{ {part}(0) }} else {{ {part}(1); {part}(2) }}\n    \
                 for i in 0..<min({count}, 3) {{ Box(id: \"{id}_$i\", width: {column}, height: 24px) }}\n  }}\n}}",
                self.one_of(SPACES)
            ),
        ];
        let places = self.places(&[format!("{id}_0")]);
        let mut steps = places.clone();
        for _ in 0..self.rng.below(3) + 1 {
            steps.push(self.sizes());
            steps.extend(places.clone());
        }
        Scene { items, steps }
    }

    /// Themes in themes, templates that use others, and rules.
    fn styled(&mut self, name: &str) -> Scene {
        let [theme, other, quiet, wide, part] = [(); 5].map(|()| self.type_name());
        let [group, id, shown] = [(); 3].map(|()| self.text_name());
        let (a, b, c) = (self.length(1, 9), self.length(1, 9), self.length(1, 9));
        let items = vec![
            format!(
                "theme {theme}: Base {{\n  look {{ hue = {}.0; density = 1.{} }}\n  space {{ {group} = space.md + {a} }}\n}}",
                self.rng.below(360),
                self.rng.below(3)
            ),
            format!(
                "theme {other}: {theme} {{\n  look {{ dark = {} }}\n  space {{ md = {b} }}\n}}",
                self.chance(50)
            ),
            format!(
                "template {quiet} for View {{\n  set pad = space.sm\n  when hovered {{ set pad = {} }}\n}}",
                self.one_of(SPACES)
            ),
            format!(
                "template {wide}(by: px = {c}) for {part} {{\n  use {quiet}\n  set pad_x = by\n  when self.width > 400px {{ set pad_y = by }}\n}}"
            ),
            format!(
                "component {part} {{\n  property {shown}: string\n  computed inside = space.md\n  \
                 mount {{ print(\"{shown} ${shown} $inside ${{space.sm}} ${{look.dark}}\") }}\n  \
                 watch inside {{ print(\"{shown} ${shown} $inside\") }}\n  \
                 Box(id: {shown}, width: .fill) {{\n    Box(id: \"${{{shown}}}_in\", width: space.md, height: 16px)\n  }}\n}}"
            ),
            format!(
                "component {name} {{\n  state on = false\n  Column(when on {{ set gap = space.md }}) {{\n    \
                 {part}(\"{id}1\", use {quiet})\n    {part}(\"{id}2\", use {wide}, theme: {theme}.dark, pad_top: raw 0px)\n    \
                 {part}(\"{id}3\", use {wide}(by: {a}), theme: if on {{ {other} }} else {{ {theme} }})\n    \
                 Switch(\"{id}\", value: bind on)\n  }}\n}}"
            ),
        ];
        let ids: Vec<String> = (1..=3)
            .flat_map(|i| [format!("{id}{i}"), format!("{id}{i}_in")])
            .collect();
        let mut steps = self.places(&ids);
        steps.push(format!(
            "view.by_id(\"{id}{}\").hover()",
            self.rng.below(3) + 1
        ));
        steps.extend(self.places(&ids));
        steps.push(format!("view.find(.switch, \"{id}\").click()"));
        steps.extend(self.places(&ids));
        Scene { items, steps }
    }

    /// Items that come, go and move, with motion.
    fn moving(&mut self, name: &str) -> Scene {
        let [id, more, less] = [(); 3].map(|()| self.text_name());
        let motion = self.one_of(&[
            "motion.quick",
            "motion.settle",
            ".instant",
            "raw spring(damping: 10.0)",
            "raw linear(100ms, delay: 20ms)",
            "raw steps(4, 100ms)",
            "Motions(motion.settle, opacity: motion.quick)",
        ]);
        let enter = self.one_of(&[
            ".fade",
            ".slide_up",
            ".expand",
            ".grow",
            "Transition(collapse: true, delay: 50ms, with_parent: true)",
            "Transition(offset_x: 100%, offset_y: Offset(-8px, -50%))",
        ]);
        let exit = self.one_of(&[
            ".fade",
            ".slide_down",
            ".expand",
            "Transition(scale: 0.5, rotate: 45deg)",
            "Transition(offset_y: 100%)",
        ]);
        let shared = if self.chance(30) {
            format!(", shared: \"{id}$n\"")
        } else {
            String::new()
        };
        let change = self.one_of(&[
            "numbers.reversed()",
            "numbers.concat([numbers.count])",
            "numbers.map(n => n + 1)",
            "numbers.drop(1)",
        ]);
        let items = vec![format!(
            "component {name} {{\n  state numbers = [0, 1, 2]\n  Column(gap: space.xs) {{\n    for n in numbers key n {{\n      \
             Row(id: \"{id}$n\", height: {}, enter: {enter}, exit: {exit}, animate: {motion}{shared}, on disappear => print(\"{id} $n goes\")) \
             {{ Box(width: 20px, height: 8px, on appear => print(\"{id} $n comes\")) }}\n    }}\n    \
             Button(on click => numbers = {change}) {{ \"{more}\" }}\n    \
             Button(on click => numbers = numbers.take(1)) {{ \"{less}\" }}\n  }}\n}}",
            self.length(2, 12)
        )];
        let mut steps = self.places(&[format!("{id}0"), format!("{id}2")]);
        for _ in 0..self.rng.below(3) + 1 {
            let label = if self.chance(70) { &more } else { &less };
            steps.push(format!("view.find(.button, \"{label}\").click()"));
            steps.push(format!(
                "clock.advance({}ms)",
                self.rng.pick(&[0, 16, 50, 1000, 5000])
            ));
        }
        Scene { items, steps }
    }

    /// Something in front of the rest, that closes.
    fn layered(&mut self, name: &str) -> Scene {
        let [open, id, inner, behind] = [(); 4].map(|()| self.text_name());
        let anchor = self.one_of(&[
            ".below",
            ".below_end",
            ".below_center",
            ".above",
            ".after",
            ".before",
            ".caret",
            ".window",
            ".window_top",
            ".window_end",
            ".window_top_start",
            ".window_bottom_start",
            ".window_bottom_end",
        ]);
        let modal = self.chance(40);
        let dismiss = if self.chance(75) {
            format!(", on dismiss {{ print(\"{id} closes\"); {open} = false }}")
        } else {
            String::new()
        };
        let focus = if self.chance(40) {
            ", autofocus: true"
        } else {
            ""
        };
        let items = vec![format!(
            "component {name} {{\n  state {open} = {}\n  Column(align: .start) {{\n    \
             Row {{\n      Button(on click {{ print(\"{behind}\"); {open} = !{open} }}) {{ \"{behind}\" }}\n      \
             if {open} {{\n        Layer(id: \"{id}\", anchor: {anchor}, modal: {modal}, gap: {}{dismiss}) {{\n          \
             Column(width: {}, height: {}, on focus => print(\"{id} focus\"), on blur => print(\"{id} blur\")) {{\n            \
             Button({}on click => print(\"{inner}\")) {{ \"{inner}\" }}\n          }}\n        }}\n      }}\n    }}\n  }}\n}}",
            self.chance(20),
            self.one_of(SPACES),
            self.length(30, 60),
            self.length(12, 40),
            if focus.is_empty() {
                ""
            } else {
                "autofocus: true, "
            },
        )];
        let mut steps = vec![format!(
            "print(\"{id} ${{view.has(.button, \"{inner}\")}}\")"
        )];
        for _ in 0..self.rng.below(4) + 2 {
            let step = match self.rng.below(5) {
                0 | 1 => format!(
                    "if view.has(.button, \"{behind}\") {{ view.find(.button, \"{behind}\").click() }}"
                ),
                2 => format!(
                    "if view.has(.button, \"{inner}\") {{ view.find(.button, \"{inner}\").click() }}"
                ),
                3 => "view.press(.escape)".to_string(),
                _ => "view.press(.tab)".to_string(),
            };
            steps.push(step);
            steps.push(format!(
                "print(\"{id} ${{view.has(.button, \"{inner}\")}}\")"
            ));
        }
        Scene { items, steps }
    }

    /// Stops of the Tab key, in groups and out of them.
    fn focused(&mut self, name: &str) -> Scene {
        let ids: Vec<String> = (0..self.rng.below(4) + 4)
            .map(|_| self.text_name())
            .collect();
        let mut views = Vec::new();
        for id in &ids {
            let mut args = vec![
                format!("on focus => print(\"{id} focus\")"),
                format!("on blur => print(\"{id} blur\")"),
            ];
            if self.chance(25) {
                args.push(format!("tab_index: {}", self.rng.range(-1, 3)));
            }
            if self.chance(15) {
                args.push("disabled: true".into());
            }
            views.push(match self.rng.below(3) {
                0 => format!("Box(id: \"{id}\", height: 24px, focusable: true, {})", args.join(", ")),
                1 => format!("Button({}, on click => print(\"{id} click\")) {{ \"{id}\" }}", args.join(", ")),
                _ => format!("Row(id: \"{id}\", {}) {{ Checkbox(\"{id}\", value: true, on change(_) => print(\"{id} change\")) }}", args.join(", ")),
            });
        }
        if self.chance(80) {
            let at = self.rng.below(views.len() - 2);
            let group: Vec<String> = views.drain(at..at + 3).collect();
            let axis = self.one_of(&[".vertical", ".horizontal", ".both"]);
            views.insert(
                at,
                format!("Column(focus_group: {axis}) {{ {} }}", group.join("; ")),
            );
        }
        let items = vec![format!(
            "component {name} {{\n  Column {{\n    {}\n  }}\n}}",
            views.join("\n    ")
        )];
        let mut steps = Vec::new();
        for _ in 0..self.rng.below(8) + 4 {
            steps.push(match self.rng.below(8) {
                0..=2 => "view.press(.tab)".to_string(),
                3 => "view.press(.tab, Modifiers(shift: true))".to_string(),
                4 => format!(
                    "view.press({})",
                    self.one_of(&[".down", ".up", ".left", ".right", ".home", ".end"])
                ),
                5 => format!(
                    "view.press({})",
                    self.one_of(&[".enter", ".space", ".escape"])
                ),
                _ => {
                    let id = self.rng.pick(&ids).clone();
                    format!(
                        "if view.has(.button, \"{id}\") {{ view.find(.button, \"{id}\").click() }}"
                    )
                }
            });
        }
        Scene { items, steps }
    }

    /// Handlers for keys, from the inside out.
    fn keyed_view(&mut self, name: &str) -> Scene {
        let [outer, inner, count] = [(); 3].map(|()| self.text_name());
        let key = self.one_of(&[
            ".down",
            ".up",
            ".enter",
            ".space",
            ".page_down",
            ".f1",
            ".backspace",
        ]);
        let is_used = self.chance(50);
        let items = vec![format!(
            "component {name} {{\n  state {count} = 0\n  Column(on key(k) {{\n    print(\"{outer} ${{k.named.name}} ${{k.text}} ${{k.command}}\")\n    \
             if k.shortcut(\"s\") {{ {count} = 100; return true }}\n  }}) {{\n    \
             Box(id: \"{inner}\", height: 24px, focusable: true, on key(k) {{\n      if k.is({key}) {{ {count} += 1; return {is_used} }}\n      \
             return k.text == \"x\"\n    }}, on increment => {count} += 10, on decrement => {count} -= 10)\n    \
             Text(\"{count} ${count}\", id: \"{count}\")\n  }}\n}}"
        )];
        let mut steps = vec![format!("view.by_id(\"{inner}\").focus()")];
        for _ in 0..self.rng.below(5) + 3 {
            steps.push(match self.rng.below(5) {
                0 => format!("view.press({key})"),
                1 => format!(
                    "view.press({})",
                    self.one_of(&[".up", ".down", ".left", ".right", ".enter", ".delete"])
                ),
                2 => "view.shortcut(\"s\")".to_string(),
                _ => format!(
                    "view.type(\"{}\")",
                    self.one_of(&["x", "ab", "é", "A x", "👍🏽"])
                ),
            });
            steps.push(format!("print(view.by_id(\"{count}\").text)"));
        }
        Scene { items, steps }
    }

    /// Texts and pictures from the clipboard, for a field whose program knows its selection and for the views around it.
    fn pasted(&mut self, name: &str) -> Scene {
        let [field, outer, inner] = [(); 3].map(|()| self.text_name());
        let taken = match self.rng.below(4) {
            0 => format!("if text.count > 9 {{ {field} }} else {{ text }}"),
            1 => "text.upper()".to_string(),
            _ => "text".to_string(),
        };
        let most = self.one_of(&["", " max_length: 8,"]);
        let items = vec![format!(
            "component {name} {{\n  state {field} = \"abcd\"\n  state chosen = TextRange.at(0)\n  \
             Column(on paste(all) => print(\"{outer} ${{all.count}}\")) {{\n    \
             TextInput(\n      {field},\n      label: \"{field}\",{most}\n      selection: chosen,\n      \
             on selection_change(range) {{\n        print(\"{field} ${{range.start}} ${{range.end}} ${{range.caret_first}}\")\n        \
             chosen = range\n      }},\n      \
             on change(text) {{\n        print(\"{field} $text\")\n        {field} = {taken}\n      }},\n    )\n    \
             Box(id: \"{inner}\", height: 24px, focusable: true, on paste(all) => print(\"{inner} ${{all.count}}\"))\n  }}\n}}"
        )];
        let to_field = format!("view.find(.text_field, \"{field}\").focus()");
        let mut steps = vec![to_field.clone()];
        for _ in 0..self.rng.below(6) + 4 {
            steps.push(match self.rng.below(8) {
                0 => format!("view.by_id(\"{inner}\").focus()"),
                1 => to_field.clone(),
                2..=3 => format!(
                    "view.select({})",
                    self.one_of(&["0, 2", "1, 1", "2, 0", "3, 4"])
                ),
                4 => "view.type(\"é\")".to_string(),
                _ => format!(
                    "view.paste([{}])",
                    self.one_of(&[
                        ".text(\"xy\")",
                        ".text(\"ab\")",
                        ".text(\"👍🏽\"), .text(\"z\")",
                        ".picture([137, 80]), .text(\"q r\")",
                        ".picture([137, 80])",
                        "",
                    ])
                ),
            });
        }
        steps.push(format!("print(view.find(.text_field, \"{field}\").value)"));
        Scene { items, steps }
    }

    /// A gesture with phases, that claims presses or not.
    fn gesture(&mut self, name: &str) -> Scene {
        let [swipe, idle, pressed, moving] = [
            self.type_name(),
            self.text_name(),
            self.text_name(),
            self.text_name(),
        ];
        let [id, begun, ended] = [(); 3].map(|()| self.text_name());
        let least = self.length(1, 20);
        let (at, place) = if self.set.measures {
            ("at", " ${at.x} ${at.y}")
        } else {
            ("_", "")
        };
        let claim = if self.chance(60) {
            "claim()\n      "
        } else {
            ""
        };
        let early = if self.chance(20) {
            "claim()\n      "
        } else {
            ""
        };
        let items = vec![
            format!(
                "gesture {swipe}(least: px = {least}) {{\n  event {begun}(at: Point)\n  event {ended}?(moved: px, to: Direction)\n  \
                 state origin: Point = .zero\n  when {idle} {{\n    on pointer_down(p) {{\n      origin = p.position\n      {early}go {pressed}\n    }}\n  }}\n  \
                 when {pressed} {{\n    on pointer_move(p) => if (p.position.x - origin.x).abs() > least {{\n      {claim}{begun}(p.position)\n      \
                 go {moving}\n    }}\n    on pointer_up => go {idle}\n  }}\n  \
                 when {moving} {{\n    on pointer_up(p) {{\n      {ended}(p.position.x - origin.x, Direction.between(origin, p.position))\n      \
                 go {idle}\n    }}\n    on pointer_cancel => print(\"{moving}\")\n  }}\n}}"
            ),
            format!(
                "component {name} {{\n  Column(on pointer_down(_) => print(\"{id} down\"), on pointer_cancel(_) => print(\"{id} cancel\")) {{\n    \
                 Box(\n      id: \"{id}\", width: 200px, height: 60px, label: \"{id}\",\n      on click => print(\"{id} click\"),\n      \
                 use {swipe}(\n        on {begun}({at}) => print(\"{begun}{place}\"),\n        \
                 on {ended}(moved, to) => print(\"{ended} $moved ${{to.name}}\"),\n      ),\n    )\n  }}\n}}"
            ),
        ];
        let mut steps = Vec::new();
        for _ in 0..self.rng.below(3) + 2 {
            steps.push(if self.chance(30) {
                format!("view.by_id(\"{id}\").click()")
            } else {
                let x = 10 * self.rng.range(-9, 9);
                let y = 10 * self.rng.range(-2, 2);
                format!("view.by_id(\"{id}\").drag(by: Point({x}px, {y}px))")
            });
        }
        Scene { items, steps }
    }

    /// A list that is scrolled, perhaps lazy. How many items a lazy list makes is left open, so
    /// only its position is printed.
    fn scrolled(&mut self, name: &str) -> Scene {
        let [id, count, item] = [(); 3].map(|()| self.text_name());
        let lazy = self.chance(60);
        let sticky = if self.chance(40) {
            "Box(height: 20px, sticky: .top)\n      "
        } else {
            ""
        };
        let end = self.chance(30);
        let items = vec![format!(
            "component {name} {{\n  state {count} = {}\n  Column {{\n    \
             Scroll(id: \"{id}\", height: {}, stick_to_end: {end}, on change(p) => print(\"{id} ${{p.offset.y}} ${{p.at_end}}\")) {{\n      {sticky}\
             Column(lazy: {lazy}) {{\n        for {item} in 0..<{count} key {item} {{ Box(id: \"{id}_${item}\", height: 40px) }}\n      }}\n    }}\n    \
             Button(on click => {count} {}) {{ \"{count}\" }}\n  }}\n}}",
            self.rng.below(200) + 5,
            self.length(20, 60),
            self.one_of(&["+= 1", "+= 20", "= 3", "/= 2"]),
        )];
        let mut steps = Vec::new();
        for _ in 0..self.rng.below(4) + 2 {
            steps.push(match self.rng.below(5) {
                0 => format!("view.find(.button, \"{count}\").click()"),
                1 => format!("print(\"{id} ${{corners(view.by_id(\"{id}\").bounds)}}\")"),
                _ => {
                    let by = 40 * self.rng.range(-20, 60);
                    format!("view.by_id(\"{id}\").scroll(by: Point(0px, {by}px))")
                }
            });
        }
        Scene { items, steps }
    }

    /// A list that a finger pulls down beyond its start, perhaps again before it has gone back. What is new in it is seen while the finger still
    /// holds it. The view in it hears of the press. The finger is never put on the list itself: pages in Node don't know what is in its middle.
    fn pulled(&mut self, name: &str) -> Scene {
        let [id, count, far, item] = [(); 4].map(|()| self.text_name());
        let height = self.length(20, 60);
        let more = self.one_of(&["+= 1", "+= 20", "= 0", "/= 2"]);
        let least = 10 * self.rng.below(8);
        let items = vec![format!(
            "component {name} {{\n  state {count} = {}\n  state {far} = 0px\n  Column {{\n    \
             Scroll(id: \"{id}\", width: 200px, height: {height}, on pull(p) {{\n      \
             if p.let_go {{ print(\"{id} ${{p.distance.rounded()}}\") }}\n      \
             if p.let_go && p.distance >= {least}px {{ {count} {more} }}\n      \
             {far} = if p.let_go {{ 0px }} else {{ p.distance }}\n    }}) {{\n      \
             if {far} >= {least}px {{ Text(\"{id} is ${{{far}.rounded()}}\") }}\n      \
             Box(id: \"{id}_box\", height: 40px, on pointer_down(_) => print(\"{id} down\"), on pointer_cancel(_) => print(\"{id} cancel\"))\n      \
             for {item} in 0..<{count} key {item} {{ Box(height: 40px) }}\n    }}\n    \
             Text(\"{id} has ${count}\")\n  }}\n}}",
            self.rng.below(30),
        )];
        let mut steps = Vec::new();
        for _ in 0..self.rng.below(4) + 2 {
            steps.push(match self.rng.below(5) {
                0 => {
                    let by = 40 * self.rng.range(-20, 10);
                    format!("view.by_id(\"{id}\").scroll(by: Point(0px, {by}px))")
                }
                1 => "view.settle()".into(),
                2 => "print(\"text: ${view.text.words().join(\" \")}\")".into(),
                _ => {
                    let by = 10 * self.rng.range(-3, 25);
                    let rest = self.one_of(&["", "\nview.settle()"]);
                    format!("view.by_id(\"{id}_box\").pull({by}px){rest}")
                }
            });
        }
        Scene { items, steps }
    }

    /// `drag`, `hover` and the `pointer_` events of views in views, with buttons that are disabled
    /// or in links.
    fn dragged(&mut self, name: &str) -> Scene {
        let [outer, inner, off] = [(); 3].map(|()| self.text_name());
        let (down, up) = if self.set.measures {
            (
                " ${p.position.x} ${p.clicks}",
                ("pointer_up(p)", " ${p.position.x}"),
            )
        } else {
            (" ${p.clicks}", ("pointer_up(_)", ""))
        };
        // Positions of the interpreter have less digits than those of a page.
        let moved = if self.set.measures {
            " ${d.phase.name} ${d.offset.x}"
        } else {
            " ${d.phase.name} ${(d.offset.x / 1px).round()}"
        };
        let mut say = |view: &str| {
            let mut all = Vec::new();
            for (event, with) in [
                ("pointer_down(p)", down),
                up,
                ("pointer_cancel(_)", ""),
                ("hover(inside)", " $inside"),
                ("drag(d)", moved),
                ("double_click(_)", ""),
            ] {
                if self.chance(45) {
                    let word = event.split('(').next().unwrap_or(event);
                    all.push(format!("on {event} => print(\"{view} {word}{with}\")"));
                }
            }
            all
        };
        let (a, b) = (say(&outer), say(&inner));
        let items = vec![format!(
            "component {name} {{\n  state {off} = false\n  Column(id: \"{outer}\", pad: space.md, disabled: {off}{}) {{\n    \
             Box(id: \"{inner}\", width: 120px, height: 40px{})\n    \
             Row(label: \"{inner}\", height: 40px, on click => print(\"{inner} row\")) {{\n      \
             Button(on click {{ print(\"{off}\"); {off} = !{off} }}) {{ \"{off}\" }}\n    }}\n  }}\n}}",
            a.iter().map(|h| format!(", {h}")).collect::<String>(),
            b.iter().map(|h| format!(", {h}")).collect::<String>(),
        )];
        let mut steps = Vec::new();
        for _ in 0..self.rng.below(4) + 3 {
            steps.push(match self.rng.below(6) {
                0 => format!("view.by_id(\"{inner}\").hover()"),
                1 => format!("view.by_id(\"{inner}\").double_click()"),
                2 => format!("view.find(.button, \"{off}\").click()"),
                // What is at its middle depends on sizes.
                3 if self.set.measures => format!("view.by_id(\"{outer}\").click()"),
                _ => format!(
                    "view.by_id(\"{inner}\").drag(by: Point({}px, 0px))",
                    5 * self.rng.range(-20, 20)
                ),
            });
        }
        Scene { items, steps }
    }

    /// Text in parts, and what assistive technology is told.
    fn spans(&mut self, name: &str) -> Scene {
        let [id, word, other] = [(); 3].map(|()| self.text_name());
        let overflow = self.one_of(&[".wrap", ".ellipsis", ".clip"]);
        let live = self.one_of(&[".polite", ".assertive", ".off"]);
        let items = vec![format!(
            "component {name} {{\n  state {word} = {}\n  Column(role: .{}, label: \"{id}\") {{\n    \
             Text(overflow: {overflow}, max_lines: {}, live: {live}) {{\n      \"{word} \"\n      Span(\"${word}\", color: color.danger, underline: {})\n    }}\n    \
             Text(\"{other}\", level: {}, hidden: {})\n    \
             Box(role: .slider, label: \"{other}\", focusable: true, value_now: float({word}), value_max: 10.0, height: 24px, \
             on increment => {word} += 1, on decrement => {word} -= 1)\n    \
             Box(role: .checkbox, label: \"{id}\", checked: if {word} % 2 == 0 {{ .on }} else {{ .mixed }}, expanded: false, hint: \"{other}\")\n  }}\n}}",
            self.rng.below(5),
            self.one_of(&["group", "form", "main", "list", "generic"]),
            self.rng.below(3),
            self.chance(50),
            // From 1 to 3 would leave out a level, which is a warning.
            self.rng.below(3),
            self.chance(20),
        )];
        let mut steps = vec!["print(view.spoken.join(\" | \"))".to_string()];
        steps.push(format!("view.find(.slider, \"{other}\").focus()"));
        for _ in 0..self.rng.below(3) + 1 {
            steps.push(format!(
                "view.press({})",
                self.one_of(&[".up", ".down", ".left", ".right"])
            ));
            steps.push("print(view.spoken.join(\" | \"))".to_string());
        }
        Scene { items, steps }
    }
}
