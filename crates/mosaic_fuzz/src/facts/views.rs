//! Writing views. The `if` around a view says something about a value when its condition is evaluated. The code in its block runs at other
//! times too: whenever something in it has changed, when the view leaves, and when a handler reads a name.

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
        let roll = self.rng.below(5);
        if roll > 1 || self.types[ty].base != Base::Int {
            return self.guarded(focus);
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
                    self.guarded(name)
                )
            }
            _ => {
                let test = loop {
                    let (test, _, is_opposite) = self.tested(name);
                    if !is_opposite {
                        break test;
                    }
                };
                let block = self.asking(name).unwrap_or_default();
                format!(
                    "    if let seen = some({}), {test} {{\n{block}    }}\n",
                    place.text
                )
            }
        };
        self.foci.pop();
        view
    }

    /// An `if` with the condition of a value, and something in its block that asks for its type.
    fn guarded(&mut self, focus: usize) -> String {
        let (test, _, is_opposite) = self.tested(focus);
        if self.rng.chance(20) {
            let test = if is_opposite {
                format!("!({test})")
            } else {
                test
            };
            return self.rule(focus, &test).unwrap_or_default();
        }
        let start = if is_opposite {
            "{ Text(\"\") } else {"
        } else {
            "{"
        };
        self.asking(focus).map_or(String::new(), |block| {
            format!("    if {test} {start}\n{block}    }}\n")
        })
    }

    /// A rule of a style that asks for the type of a value, if the program may have it.
    fn rule(&mut self, focus: usize, test: &str) -> Option<String> {
        let ways = Ways {
            rules: true,
            ..Ways::NONE
        };
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let doubt = (!self.is_certain(focus)).then_some(ways);
        let ask = self.marked(&place.text, place.vars, doubt);
        if !self.ways.has(ways) {
            return None;
        }
        self.declare_once(format!("func shown{ty}(it: T{ty}) -> Ratio = 50%\n"));
        Some(format!(
            "    Text(\"\", when {test} {{ set opacity = shown{ty}({ask}) }})\n"
        ))
    }

    /// Something that asks for the type of a value in the block of its condition, if the program may have it.
    fn asking(&mut self, focus: usize) -> Option<String> {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let is_name = place.vars.is_empty();
        let of_states = u32::from(!is_name);
        let kind = self.rng.weighted([2, 1, 2, 2 * of_states, 2 * of_states]);
        let ways = match kind {
            2 if !is_name => Ways {
                exits: true,
                ..Ways::NONE
            },
            3 => Ways {
                view_names: true,
                ..Ways::NONE
            },
            4 => Ways {
                during_updates: true,
                ..Ways::NONE
            },
            _ => Ways::NONE,
        };
        let is_doubtful = ways != Ways::NONE && !self.is_certain(focus);
        let ask = self.marked(&place.text, place.vars, is_doubtful.then_some(ways));
        let mut state = String::new();
        let block = match kind {
            0 => format!("Need{ty}(it: {ask})"),
            1 => format!("Text(\"\", enter: leave{ty}({ask}))"),
            2 => format!("Text(\"\", exit: leave{ty}({ask}))"),
            3 => {
                let (bad, need) = (self.other_value(focus, false), self.needing(ty));
                format!(
                    "let seen: T{ty} = {ask}\n      Runs(on ready => {{ {bad}; let _ = {need}(seen) }})"
                )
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
        let shown = self.types[ty].subject("it");
        self.declare_once(format!(
            "component Need{ty} {{\n  property it: T{ty}\n  Text(\"${{{shown}}}\")\n}}\nfunc leave{ty}(it: T{ty}) -> Transition = .fade\n"
        ));
        Some(format!("      {block}\n"))
    }

    /// A statement that gives a value another one, for which the condition holds or doesn't.
    fn other_value(&mut self, focus: usize, fits: bool) -> String {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let ty = self.types[ty];
        if !place.is_target {
            let Var { name, kind, .. } = self.vars[place.vars[0]].clone();
            return format!("{name} = {}", self.spoil(kind));
        }
        let n = if fits {
            ty.good(&mut self.rng)
        } else {
            ty.bad(&mut self.rng)
        };
        let n = (place.within).map_or(n, |[first, last]| n.clamp(first, last));
        format!("{} = {}", place.text, ty.value(n))
    }
}
