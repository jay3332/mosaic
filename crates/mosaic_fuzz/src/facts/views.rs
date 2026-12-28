//! Writing views. The `if` around a view says something about a value when its condition is evaluated. The code in its block runs at other
//! times too: whenever something in it has changed, when the view leaves, when a handler has waited, and when one reads a name. The views may
//! also come from a function or another component, which knows the value by the name of a parameter or property.

use super::Ways;
use super::places::{Base, Home, Kind, Place, Var};
use super::write::{Focus, Writer};

impl Writer {
    /// Views around what the states of the component say, each in an `if` with the condition of a refinement type.
    pub fn views(&mut self) -> String {
        let foci = 0..self.foci.len();
        let shown: Vec<usize> = foci.filter(|focus| self.is_shown(*focus)).collect();
        let mut views = String::new();
        if shown.is_empty() || self.rng.chance(60) {
            return views;
        }
        for _ in 0..self.rng.range(1, 3) {
            let focus = *self.rng.pick(&shown);
            views.push_str(&self.view(focus));
        }
        views
    }

    /// Whether a view can read a value, and the checker sees that it is the same one twice. An item that isn't there would end the program.
    fn is_shown(&self, focus: usize) -> bool {
        let place = &self.foci[focus].place;
        let mut vars = place.vars.iter();
        !place.vars.is_empty()
            && vars.all(|var| self.vars[*var].home == Home::State)
            && place.is_same
            && !place.is_function_value
            && !place.text.contains('[')
    }

    fn view(&mut self, focus: usize) -> String {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        if self.rng.chance(40) {
            return self.given_on(focus).unwrap_or_default();
        }
        let roll = self.rng.below(5);
        if roll > 1 || self.types[ty].base != Base::Int {
            return self.guarded(focus, focus);
        }
        let is_list = |var: &&Var| var.kind == Kind::List && var.home == Home::State;
        let list = self.vars.iter().find(is_list).map(|var| var.name.clone());
        // The names that a `for` or an `if` binds keep their values while the view leaves.
        self.foci.push(Focus {
            place: Place::new("seen".to_string(), Base::Int, Vec::new()),
            ty,
            name_of: None,
            is_old: false,
        });
        let name = self.foci.len() - 1;
        let view = match list {
            Some(list) if roll == 0 => {
                format!(
                    "    for seen in {list} key seen {{\n{}    }}\n",
                    self.guarded(name, focus)
                )
            }
            _ => {
                let test = loop {
                    let (test, _, is_opposite) = self.tested(name);
                    if !is_opposite {
                        break test;
                    }
                };
                let block = self.asking(name, focus).unwrap_or_default();
                format!(
                    "    if let seen = some({}), {test} {{\n{block}    }}\n",
                    place.text
                )
            }
        };
        self.foci.pop();
        view
    }

    /// An `if` with the condition of a value, and something in its block that asks for its type. `of` is the value that it is a name of, or
    /// the same.
    fn guarded(&mut self, focus: usize, of: usize) -> String {
        let (test, _, is_opposite) = self.tested(focus);
        if self.rng.chance(20) {
            let test = if is_opposite {
                format!("!({test})")
            } else {
                test
            };
            return self.rule(focus, &test);
        }
        let start = if is_opposite {
            "{ Text(\"\") } else {"
        } else {
            "{"
        };
        self.asking(focus, of).map_or(String::new(), |block| {
            format!("    if {test} {start}\n{block}    }}\n")
        })
    }

    /// A rule of a style that asks for the type of a value.
    fn rule(&mut self, focus: usize, test: &str) -> String {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let doubt = place.is_unsure.then_some(Ways::NONE);
        let ask = self.marked(&place.text, place.vars, doubt);
        self.declare_once(format!("func shown{ty}(it: T{ty}) -> Ratio = 50%\n"));
        format!("    Text(\"\", when {test} {{ set opacity = shown{ty}({ask}) }})\n")
    }

    /// Something that asks for the type of a value in the block of its condition, if the program may have it.
    fn asking(&mut self, focus: usize, of: usize) -> Option<String> {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let is_name = place.vars.is_empty();
        let of_states = u32::from(!is_name);
        let kind = self
            .rng
            .weighted([2, 1, 2, 2 * of_states, 2 * of_states, 2, 2]);
        // What a name of a view stands for can also be another one after some time.
        let waits = kind == 5 || kind == 3 && self.rng.chance(30);
        let ways = match kind {
            2 if !is_name => Ways {
                exits: true,
                ..Ways::NONE
            },
            3 => Ways {
                view_names: true,
                waits,
                ..Ways::NONE
            },
            5 => Ways {
                waits,
                ..Ways::NONE
            },
            6 => Ways {
                exits: true,
                ..Ways::NONE
            },
            4 => Ways {
                during_updates: true,
                ..Ways::NONE
            },
            _ => Ways::NONE,
        };
        let is_doubtful = ways != Ways::NONE && !self.is_certain(focus) || place.is_unsure;
        let ask = self.marked(&place.text, place.vars, is_doubtful.then_some(ways));
        let mut state = String::new();
        let block = match kind {
            0 => format!("Need{ty}(it: {ask})"),
            1 => format!("Text(\"\", enter: leave{ty}({ask}))"),
            2 => format!("Text(\"\", exit: leave{ty}({ask}))"),
            3 => {
                let (bad, need) = (self.other_value(focus, false), self.needing(ty));
                let wait = if waits {
                    "await clock.sleep(1ms); "
                } else {
                    ""
                };
                let arrow = if waits { "" } else { "=> " };
                format!(
                    "let seen: T{ty} = {ask}\n      Runs(on ready {arrow}{{ {bad}; {wait}let _ = {need}(seen) }})"
                )
            }
            5 => {
                let (bad, need) = (self.other_value(of, false), self.needing(ty));
                format!("Runs(on ready {{ {bad}; await clock.sleep(1ms); let _ = {need}({ask}) }})")
            }
            6 => {
                let need = self.needing(ty);
                format!("Text(\"\", on disappear => {{ let _ = {need}({ask}) }})")
            }
            _ => {
                let [good, bad] = [true, false].map(|fits| self.other_value(focus, fits));
                let need = format!("Need{ty}(it: {ask})");
                let changes = match self.rng.below(3) {
                    0 => format!("Text(\"\", on disappear => {{ {bad} }})"),
                    1 => format!("Leaves(act: () => {{ {bad} }})"),
                    _ => format!("Loads(on started => {{ {bad} }})"),
                };
                if changes.starts_with("Loads") {
                    format!("{changes}\n      {need}")
                } else {
                    let open = self.fresh("open");
                    state = format!("  state {open} = true\n");
                    // What stands behind it is made after the change, or is there already and has to follow another one.
                    if self.rng.chance(50) {
                        format!(
                            "if {open} {{ {changes} }} else {{ {need} }}\n      Runs(on ready => {{ {open} = false }})"
                        )
                    } else {
                        format!(
                            "if {open} {{ {changes} }}\n      {need}\n      Runs(on ready => {{ {open} = false; {good} }})"
                        )
                    }
                }
            }
        };
        if !self.ways.has(ways) {
            return None;
        }
        self.members.push_str(&state);
        self.declare_takers(ty);
        Some(format!("      {block}\n"))
    }

    /// Declares what takes a value of a type in views.
    fn declare_takers(&mut self, ty: usize) {
        let shown = self.types[ty].subject("it");
        self.declare_once(format!(
            "component Need{ty} {{\n  property it: T{ty}\n  Text(\"${{{shown}}}\")\n}}\nfunc leave{ty}(it: T{ty}) -> Transition = .fade\n"
        ));
    }

    /// Gives a value to something that has the views and knows it as `it`: a function of the module or of the component, a lambda in another
    /// component, or another component. Only the first and the last need somebody else to change the value.
    fn given_on(&mut self, focus: usize) -> Option<String> {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let base = self.types[ty].base_type();
        let (form, bad) = (self.rng.below(4), self.other_value(focus, false));
        let set = if matches!(form, 0 | 3) {
            "set()"
        } else {
            bad.as_str()
        };
        self.foci.push(Focus {
            place: Place::new("it".to_string(), place.base, Vec::new()),
            ty,
            name_of: None,
            is_old: false,
        });
        let it = self.foci.len() - 1;
        let is_in_mount = form == 3 && self.rng.chance(30);
        let whole = if is_in_mount {
            Some(self.mounted(it, set))
        } else {
            self.block_of(it, set, form)
                .map(|block| self.whole(it, &block, form))
        };
        self.foci.pop();
        let (whole, name) = (whole?, self.fresh("part"));
        let given = &place.text;
        let used = match form {
            0 => {
                self.declare(format!(
                    "func {name}(it: {base}, set: () -> void) -> View needs {{ clock }} {whole}"
                ));
                format!("{name}({given}, set: () => {{ {bad} }})")
            }
            1 => {
                let member = indented(&format!("func {name}(it: {base}) -> View {whole}"), 1);
                self.members.push_str(&member);
                format!("{name}({given})")
            }
            2 => {
                self.declare_once(format!(
                    "component Slot{ty} {{\n  property it: {base}\n  property row: ({base}) -> View\n  Column {{ row(it) }}\n}}\n"
                ));
                let whole = indented(&whole, 2);
                format!("Slot{ty}(it: {given}, row: it => {})", whole.trim())
            }
            _ => {
                let kid = self.fresh("Kid");
                let whole = indented(&whole, 1);
                self.declare(format!(
                    "component {kid} {{\n  property it: {base}\n  event set()\n  consume clock\n{whole}}}\n"
                ));
                format!("{kid}(it: {given}, on set => {{ {bad} }})")
            }
        };
        Some(format!("    {used}\n"))
    }

    /// The condition of a value as it stands after an `if` that shows the views when it holds.
    fn plain_test(&mut self, focus: usize) -> String {
        match self.tested(focus) {
            (test, _, false) => test,
            (test, _, true) => format!("!({test})"),
        }
    }

    /// A `mount` that waits between the test and the use.
    fn mounted(&mut self, it: usize, set: &str) -> String {
        let (test, ty) = (self.plain_test(it), self.foci[it].ty);
        let ways = Ways {
            properties: true,
            waits: true,
            ..Ways::NONE
        };
        let need = self.needing(ty);
        let ask = match self.ways.has(ways) {
            true => self.marked("it", Vec::new(), Some(ways)),
            false => self.types[ty].certain(),
        };
        format!(
            "mount {{\n  if {test} {{\n    {set}\n    await clock.sleep(1ms)\n    let _ = {need}({ask})\n  }}\n}}\nText(\"\")\n"
        )
    }

    /// Views that ask for the type of `it` where its condition holds, if the program may have them.
    fn block_of(&mut self, it: usize, set: &str, form: usize) -> Option<String> {
        let is_component = form == 3;
        let ty = self.foci[it].ty;
        let kind = self.rng.weighted([1, 2, 3, 4, 1]);
        let ways = Ways {
            view_functions: !is_component,
            properties: is_component,
            exits: kind == 1 || kind == 2,
            waits: kind == 3,
            ..Ways::NONE
        };
        // A view gets what its condition says, but the checker doesn't see it for the parameter of a lambda (see `refused.txt`).
        let ways = if kind == 0 { Ways::NONE } else { ways };
        let doubt = (kind != 0 || form == 2).then_some(ways);
        if doubt.is_some_and(|ways| !self.ways.has(ways)) {
            return None;
        }
        let ask = self.marked("it", Vec::new(), doubt);
        let need = self.needing(ty);
        self.declare_takers(ty);
        let block = match kind {
            0 => format!("Need{ty}(it: {ask})\n"),
            1 => format!("Text(\"\", exit: leave{ty}({ask}))\n"),
            2 => format!("Text(\"\", on disappear => {{ let _ = {need}({ask}) }})\n"),
            3 => {
                format!(
                    "Runs(on ready {{ {set}; await clock.sleep(1ms); let _ = {need}({ask}) }})\n"
                )
            }
            _ => format!("Runs(on ready => {{ {set}; let _ = {need}({ask}) }})\n"),
        };
        // Something has to change it before the view leaves.
        let is_waiting = matches!(kind, 1 | 2) && self.rng.chance(70);
        Some(if is_waiting {
            format!("{block}Runs(on ready => {{ {set} }})\n")
        } else {
            block
        })
    }

    /// All views of a function, a lambda or a component, with the condition of `it` around a block. For a function, with what stands between
    /// its head and them.
    fn whole(&mut self, it: usize, block: &str, form: usize) -> String {
        let (test, _, is_opposite) = self.tested(it);
        let ty = self.types[self.foci[it].ty];
        let range = ty.range().filter(|_| ty.base.is_matched());
        let column = format!("Column {{\n{}}}\n", indented(block, 1));
        let none = "Text(\"\")\n".to_string();
        let either = |yes: &str, no: &str| {
            let (first, second) = if is_opposite { (no, yes) } else { (yes, no) };
            let [first, second] = [first, second].map(|views| indented(views, 1));
            format!("if {test} {{\n{first}}} else {{\n{second}}}\n")
        };
        let matched = |range: &str, arrow: &str| {
            let (block, none) = match arrow {
                " =>" => (indented(&column, 1), indented(&none, 1)),
                _ => (
                    format!("{{\n{}  }}\n", indented(block, 2)),
                    format!("{{\n{}  }}\n", indented(&none, 2)),
                ),
            };
            let (block, none) = (block.trim(), none.trim());
            format!("match it {{\n  case {range}{arrow} {block}\n  case _{arrow} {none}\n}}\n")
        };
        let is_function = form < 2;
        let views = match (self.rng.below(5), range) {
            // A component has a block, not a value.
            (0 | 1, _) if form != 3 => either(&column, &none),
            (2, Some(range)) if form != 3 => matched(&range, " =>"),
            (3, Some(range)) => {
                let inner = matched(&range, "");
                format!("Column {{\n{}}}\n", indented(&inner, 1))
            }
            (4, _) if is_function => {
                return format!("{{\n{}}}\n", indented(&either(block, &none), 1));
            }
            _ => format!("Column {{\n{}}}\n", indented(&either(block, &none), 1)),
        };
        if is_function {
            format!("= {views}")
        } else {
            views
        }
    }

    /// A statement that gives a value another one, for which the condition holds or doesn't.
    fn other_value(&mut self, focus: usize, fits: bool) -> String {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let ty = self.types[ty];
        let var = place.vars[0];
        let is_whole = place.text == self.vars[var].name;
        if !place.is_target || (self.is_told(var) && !is_whole) {
            return self.spoiling(var);
        }
        let n = if fits {
            ty.good(&mut self.rng)
        } else {
            ty.bad(&mut self.rng)
        };
        let n = (place.within).map_or(n, |[first, last]| n.clamp(first, last));
        if is_whole {
            return self.setting(var, &ty.value(n));
        }
        format!("{} = {}", place.text, ty.value(n))
    }
}

/// The lines with some more steps in front of them.
fn indented(text: &str, steps: usize) -> String {
    let line = |line: &str| format!("{}{line}\n", "  ".repeat(steps));
    text.lines().map(line).collect()
}
