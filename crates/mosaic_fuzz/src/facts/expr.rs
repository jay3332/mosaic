//! Writing expressions. Each part of one may test a value, change a variable, or give a value where its refinement type is asked for,
//! and is written in the order in which it is evaluated.

use super::Ways;
use super::known::{Doubt, Facts, Known, joined};
use super::places::{Base, Home, Kind, Place, Var};
use super::write::{Focus, Layout, Writer};

/// A condition, and what is known after it.
pub(super) struct Condition {
    pub text: String,
    pub yes: Facts,
    pub no: Facts,
    /// Whether it needs parentheses beside `&&`, `||` and `!`.
    is_long: bool,
}

impl Condition {
    /// The opposite.
    pub fn negated(self) -> Self {
        Self {
            text: format!("!({})", self.text),
            yes: self.no,
            no: self.yes,
            is_long: false,
        }
    }

    pub fn in_parentheses(self) -> Self {
        Self {
            text: self.operand(),
            is_long: false,
            ..self
        }
    }

    fn operand(&self) -> String {
        if self.is_long {
            format!("({})", self.text)
        } else {
            self.text.clone()
        }
    }
}

/// A name for a condition, which stands for it as long as nothing in it has changed.
pub(super) struct Flag {
    name: String,
    yes: Facts,
    no: Facts,
    /// How often its variables had changed then, if it is pure. The name of any other says nothing.
    changes: Option<u32>,
}

/// The type that a change gives, so that it fits where it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Gives {
    Int,
    Bool,
    Maybe,
}

impl Gives {
    pub const ALL: [Self; 3] = [Self::Int, Self::Bool, Self::Maybe];

    /// The name of the functions that give it, and what they end with.
    pub fn function(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Int => ("spoil", "int", "return 1"),
            Self::Bool => ("spoiled", "bool", "return true"),
            Self::Maybe => ("taken", "int?", "return none"),
        }
    }

    /// The function of the module that runs a lambda and gives this type.
    fn runner(self) -> &'static str {
        match self {
            Self::Int => "run",
            Self::Bool => "runs",
            Self::Maybe => "ran",
        }
    }

    /// The function of a service that does. It has a name of its own, because loops look for functions of the module by the name alone.
    fn seller(self) -> &'static str {
        match self {
            Self::Int => "shop.sell",
            Self::Bool => "shop.sells",
            Self::Maybe => "shop.sold",
        }
    }
}

/// How a function of the component changes a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Changing {
    /// It assigns it.
    Plain,
    /// It calls another function of the component, or one of the module that uses a service.
    Called,
    /// It calls a lambda by a name.
    Lambda,
    /// It gives such a function a name, and calls it by that.
    Named,
    /// It hands such a function to one of the module.
    Handed,
}

/// How an expression changes a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// A function of its type is called on it, so the text names the variable that changes.
    Direct,
    /// A function of the component or struct assigns it.
    Member,
    /// A function of the module runs a lambda that assigns it.
    Lambda,
    /// A service runs such a lambda.
    Service,
    /// A function of the library runs a lambda that calls a function of the component.
    Library,
    /// A struct has a function that assigns it, and a function of the struct or of a trait calls that.
    Held,
    /// A function of the component waits, and assigns it then.
    Later,
}

impl Writer {
    /// An expression of the type `int`.
    pub fn int(&mut self, depth: u32) -> String {
        if depth == 0 || self.rng.chance(15) {
            return self.leaf();
        }
        let deeper = depth - 1;
        match self.rng.weighted([4, 2, 7, 3, 2, 2, 2, 2, 2, 1]) {
            0 => {
                let left = self.int(deeper);
                let sign = *self.rng.pick(&["+", "-", "*"]);
                format!("({left} {sign} {})", self.int(deeper))
            }
            1 => {
                let name = *self.rng.pick(&["min", "max"]);
                let left = self.int(deeper);
                format!("{name}({left}, {})", self.int(deeper))
            }
            2 => self.call(deeper),
            3 => {
                let condition = self.deciding(|w| w.condition(deeper));
                self.facts = condition.yes;
                let first = self.part(|w| w.int(deeper));
                let after = std::mem::replace(&mut self.facts, condition.no);
                let second = self.part(|w| w.int(deeper));
                self.facts = joined(&after, &self.facts);
                format!("(if {} {{ {first} }} else {{ {second} }})", condition.text)
            }
            4 => {
                let maybe = self.maybe(deeper);
                let before = self.facts.clone();
                let other = self.deciding(|w| w.int(deeper));
                self.facts = joined(&before, &self.facts);
                format!("({maybe} ?? {other})")
            }
            5 => {
                let first = self.int(deeper);
                format!("[{first}, {}].count", self.int(deeper))
            }
            6 => {
                let first = self.int(deeper);
                format!("({first}, {}).0", self.int(deeper))
            }
            7 => {
                let first = self.int(deeper);
                format!("\"${{{first}}} ${{{}}}\".count", self.int(deeper))
            }
            8 => {
                let entries = self.rng.range(1, 2);
                let entry = |w: &mut Self| {
                    let key = w.int(deeper);
                    format!("\"${{{key}}}\": {}", w.int(deeper))
                };
                let entries: Vec<String> = (0..entries).map(|_| entry(self)).collect();
                format!("[{}].count", entries.join(", "))
            }
            _ => {
                let item = self.in_lambda(|w| w.int(deeper));
                format!("[1, 2].map(_ => {item}).count")
            }
        }
    }

    /// A number, a change, or a value whose type is asked for.
    fn leaf(&mut self) -> String {
        let is_sure = self.facts.iter().any(|k| matches!(k, Known::Yes { .. }));
        match self.rng.weighted([6, if is_sure { 8 } else { 2 }, 10, 1]) {
            1 => self.change(Gives::Int),
            3 => self.counted_in_general(),
            2 => (self.wanted()).map(|focus| self.asked_by_call(focus)),
            _ => None,
        }
        .unwrap_or_else(|| self.number())
    }

    /// A call of a generic function that looks at the count of a list and then asks for the type of that count.
    fn counted_in_general(&mut self) -> Option<String> {
        let is_list = |var: &usize| {
            matches!(self.vars[*var].kind, Kind::List | Kind::Tabs) && !self.shadows.contains(var)
        };
        let lists: Vec<usize> = (0..self.vars.len()).filter(is_list).collect();
        let ints = (0..self.types.len()).filter(|ty| self.types[*ty].base == Base::Int);
        let ints: Vec<usize> = ints.collect();
        if lists.is_empty() || ints.is_empty() {
            return None;
        }
        let list = *self.rng.pick(&lists);
        let ty = *self.rng.pick(&ints);
        // Only a component may call what can have effects, and for the checker that may change any state.
        let may_call =
            self.home == Home::State && !self.here.is_pure && self.here.may_change.is_none();
        let calls = may_call && self.rng.chance(50);
        let name = if calls { "most" } else { "least" };
        if self.generals.insert((ty, calls)) {
            let count = Place::new("xs.count".to_string(), Base::Int, Vec::new());
            self.foci.push(Focus {
                place: count,
                ty,
                name_of: None,
                is_old: false,
            });
            let (test, _, is_opposite) = self.tested(self.foci.len() - 1);
            self.foci.pop();
            let test = if is_opposite {
                format!("!({test})")
            } else {
                test
            };
            let ask = self.marked("xs.count", Vec::new(), None);
            let need = self.needing(ty);
            let (param, needs, act) = if calls {
                (", act: () -> void", " needs { }", "    act()\n")
            } else {
                ("", "", "")
            };
            self.declare(format!(
                "func {name}{ty}<T>(xs: List<T>{param}) -> int{needs} {{\n  if {test} {{\n{act}    return {need}({ask})\n  }}\n  return 1\n}}\n"
            ));
        }
        if calls && let Some(state) = self.all_at(Home::State).first() {
            self.effect(*state, Ways::NONE);
        }
        let given = if calls { ", () => {}" } else { "" };
        Some(format!("{name}{ty}({}{given})", self.vars[list].name))
    }

    /// A number that nothing depends on.
    pub fn number(&mut self) -> String {
        match self.rng.below(4) {
            0 => "a".to_string(),
            1 => "b".to_string(),
            _ => self.rng.below(12).to_string(),
        }
    }

    /// An expression of the type `int?`.
    pub fn maybe(&mut self, depth: u32) -> String {
        if self.rng.chance(45)
            && let Some(change) = self.change(Gives::Maybe)
        {
            return change;
        }
        format!("some({})", self.int(depth))
    }

    /// An expression of the type `bool`, when it doesn't matter which one it is.
    pub fn boolean(&mut self, depth: u32) -> String {
        let condition = self.condition(depth);
        self.facts = joined(&condition.yes, &condition.no);
        condition.text
    }

    /// An expression of the type `bool`. What is known afterwards has to be taken from it.
    pub fn condition(&mut self, depth: u32) -> Condition {
        let deeper = depth.saturating_sub(1);
        let whole = if depth == 0 { 0 } else { 1 };
        let flag = if self.flags.is_empty() { 0 } else { 3 };
        match self
            .rng
            .weighted([7, 3, 2, flag, 5 * whole, 3 * whole, whole, whole])
        {
            0 => {
                let focus = self.rng.below(self.foci.len());
                self.test(focus)
            }
            1 => match self.change(Gives::Bool) {
                Some(change) => self.neutral(change),
                None => self.compared(deeper),
            },
            2 => self.compared(deeper),
            3 => self.flagged(),
            4 => self.deciding(|w| {
                let left = w.condition(deeper);
                w.facts = left.yes.clone();
                let right = w.condition(deeper);
                Condition {
                    text: format!("{} && {}", left.operand(), right.operand()),
                    no: joined(&left.no, &right.no),
                    yes: right.yes,
                    is_long: true,
                }
            }),
            5 => self.deciding(|w| {
                let left = w.condition(deeper);
                w.facts = left.no.clone();
                let right = w.condition(deeper);
                Condition {
                    text: format!("{} || {}", left.operand(), right.operand()),
                    yes: joined(&left.yes, &right.yes),
                    no: right.no,
                    is_long: true,
                }
            }),
            6 => self.condition(deeper).negated(),
            _ => self.quantified(deeper),
        }
    }

    /// A quantifier goes through a list until the answer is known. So nothing in it may change anything.
    fn quantified(&mut self, depth: u32) -> Condition {
        let (before, here) = (self.facts.clone(), self.here.clone());
        self.here.may_change = Some(None);
        self.begins();
        let (kind, name) = (*self.rng.pick(&["forall", "exists"]), self.fresh("q"));
        let mut head = format!("{kind} {name} in [1, 2]");
        if self.rng.chance(30) {
            let condition = self.deciding(|w| w.condition(depth));
            self.facts = condition.yes;
            head.push_str(&format!(" where {}", condition.text));
        }
        let body = self.part(|w| w.boolean(depth));
        self.here = here;
        self.facts = before;
        let text = format!("({head} {{ {body} }})");
        self.neutral(text)
    }

    /// A condition that tests nothing.
    fn neutral(&mut self, text: String) -> Condition {
        Condition {
            text,
            yes: self.facts.clone(),
            no: std::mem::take(&mut self.facts),
            is_long: false,
        }
    }

    fn compared(&mut self, depth: u32) -> Condition {
        let left = self.int(depth);
        let sign = *self.rng.pick(&["<", ">", "==", ">="]);
        let text = match self.rng.weighted([8, 2, 2]) {
            0 => format!("{left} {sign} {}", self.int(depth)),
            1 => {
                let first = self.int(depth);
                format!("{left} in {first}..{}", self.int(depth))
            }
            _ => format!("{left} in [{}]", self.int(depth)),
        };
        self.neutral(text)
    }

    /// Whether a value fits its type.
    pub fn test(&mut self, focus: usize) -> Condition {
        let (text, is_long, is_opposite) = self.tested(focus);
        let before = self.facts.clone();
        self.fails(focus);
        let no = std::mem::replace(&mut self.facts, before);
        if self.foci[focus].place.is_same {
            self.holds(focus);
        } else {
            self.fails(focus);
        }
        let yes = std::mem::take(&mut self.facts);
        let (yes, no) = if is_opposite { (no, yes) } else { (yes, no) };
        Condition {
            text,
            yes,
            no,
            is_long,
        }
    }

    /// The text of such a test, whether it needs parentheses, and whether it says the opposite.
    pub fn tested(&mut self, focus: usize) -> (String, bool, bool) {
        let ty = self.types[self.foci[focus].ty];
        let this = ty.subject(&self.foci[focus].place.text);
        let write = |n: Option<i64>| n.map(|n| ty.literal(n));
        // `!(x < 0.0)` is true for a number that is none.
        let can_be_none = ty.base.can_be_none();
        // A number in front is a `float`, also beside a `float32`.
        let is_thin = ty.base == Base::Thin;
        if self.rng.chance(8) {
            let n = ty.good(&mut self.rng);
            return (format!("{this} == {}", ty.literal(n)), false, false);
        }
        match (write(ty.first), write(ty.last)) {
            (Some(first), Some(last)) => match self.rng.below(5) {
                0 if !is_thin => (format!("{this} in {first}..{last}"), false, false),
                0 | 1 => (format!("{this} is {first}..{last}"), false, false),
                2 if !can_be_none => (format!("{this} < {first} || {this} > {last}"), true, true),
                3 if !is_thin => (
                    format!("{first} <= {this} && {last} >= {this}"),
                    true,
                    false,
                ),
                _ => (
                    format!("{this} >= {first} && {this} <= {last}"),
                    true,
                    false,
                ),
            },
            (first, last) => {
                let (n, is_first) = first
                    .map(|n| (n, true))
                    .or(last.map(|n| (n, false)))
                    .unwrap_or_default();
                let (fits, against, turned) = match is_first {
                    true => (">=", "<", "<="),
                    false => ("<=", ">", ">="),
                };
                match self.rng.below(4) {
                    0 if !can_be_none => (format!("{this} {against} {n}"), false, true),
                    1 if !is_thin => (format!("{n} {turned} {this}"), false, false),
                    _ => (format!("{this} {fits} {n}"), false, false),
                }
            }
        }
    }

    /// The name of a condition that was evaluated before. What it says ends as soon as anything in the condition changes, also what it
    /// says about something else.
    fn flagged(&mut self) -> Condition {
        let flag = &self.flags[self.rng.below(self.flags.len())];
        let vars = self.read_in(&flag.name);
        let is_same = flag.changes == Some(self.changes_in(&vars));
        let is_in = |all: &[usize]| all.iter().all(|var| vars.contains(var));
        let [yes, no] = [&flag.yes, &flag.no].map(|said| {
            let both = said.iter().zip(&self.facts).zip(&self.foci);
            let mut facts: Facts = both
                .map(|((said, now), focus)| match (said, now) {
                    (Known::No, _) | (_, Known::Yes { .. }) => now.clone(),
                    // The condition says nothing about it, though it was known then.
                    _ if !is_in(&focus.place.vars) => now.clone(),
                    (
                        Known::Yes {
                            test,
                            expression,
                            vars: tested,
                        },
                        _,
                    ) if is_same && is_in(tested) => Known::Yes {
                        test: *test,
                        expression: *expression,
                        vars: vars.clone(),
                    },
                    (Known::Yes { .. }, Known::No) => Known::Perhaps(Doubt::default()),
                    (_, Known::No) => said.clone(),
                    _ => now.clone(),
                })
                .collect();
            // Values that have a name only since then.
            facts.extend_from_slice(&self.facts[said.len()..]);
            facts
        });
        Condition {
            text: flag.name.clone(),
            yes,
            no,
            is_long: false,
        }
    }

    /// Gives a condition a name. It is pure if nothing in it changes anything.
    pub fn named(&mut self, name: String, condition: Condition, is_pure: bool) {
        let vars = self.read_in(&condition.text);
        let changes = is_pure.then(|| self.changes_in(&vars));
        self.readers.push((name.clone(), vars));
        self.facts = joined(&condition.yes, &condition.no);
        self.flags.push(Flag {
            name,
            yes: condition.yes,
            no: condition.no,
            changes,
        });
    }

    /// A call of a function that is there only for it, with parameters of all kinds.
    fn call(&mut self, depth: u32) -> String {
        let name = self.fresh("take");
        let (mut params, mut args, mut result) = (Vec::new(), Vec::new(), "1".to_string());
        let mut is_generic = false;
        for i in 0..self.rng.range(2, 4) {
            let (ty, arg) = self.argument(depth);
            if ty == "() -> int" {
                result = format!("p{i}()");
            }
            is_generic |= ty == "T" || ty == "T?";
            params.push(format!("p{i}: {ty}"));
            args.push(arg);
        }
        let generic = if is_generic { "<T>" } else { "" };
        self.declare(format!(
            "func {name}{generic}({}) -> int = {result}\n",
            params.join(", ")
        ));
        format!("{name}({})", args.join(", "))
    }

    /// The type of a parameter, and what is given for it. The checker looks at some kinds later than at others.
    fn argument(&mut self, depth: u32) -> (String, String) {
        if self.rng.chance(35)
            && let Some(focus) = self.wanted()
        {
            let ty = self.type_name(self.foci[focus].ty);
            return (ty, self.ask(focus));
        }
        let (ty, text) = match self.rng.below(14) {
            0 => ("bool", self.boolean(depth)),
            1 => ("int?", self.maybe(depth)),
            2 | 3 => ("Way", format!(".one({})", self.int(depth))),
            4 | 5 => {
                let first = self.int(depth);
                ("Way", format!(".two({first}, {})", self.int(depth)))
            }
            6 => ("List<int>", format!("[{}]", self.int(depth))),
            7 => ("float", format!("real({})", self.int(depth))),
            8 => ("string", format!("\"${{{}}}\"", self.int(depth))),
            9 => ("(int, float)", format!("({}, 1)", self.int(depth))),
            10 => {
                let body = self.in_lambda(|w| w.int(depth));
                ("() -> int", format!("() => {body}"))
            }
            11 => ("T", self.int(depth)),
            12 => {
                let condition = self.deciding(|w| w.boolean(0));
                ("T?", format!("if {condition} {{ none }} else {{ 1 }}"))
            }
            _ => ("int", self.int(depth)),
        };
        (ty.to_string(), text)
    }

    /// Writes the body of a lambda without effects. It has copies of the variables of the function, but reads states when it is called.
    pub fn in_lambda(&mut self, write: impl FnOnce(&mut Self) -> String) -> String {
        let (facts, here) = (self.facts.clone(), self.here.clone());
        self.forget_all_at(Home::State);
        self.here.is_pure = true;
        let written = self.alone(write);
        self.here = here;
        self.facts = facts;
        written
    }

    /// Nothing is known any more about the variables that are declared in the same place, such as the states where a lambda runs.
    pub fn forget_all_at(&mut self, home: Home) {
        self.calls += 1;
        let homes: Vec<Home> = self.vars.iter().map(|var| var.home).collect();
        self.forget(|var| homes[var] == home, Ways::NONE);
    }

    /// The values that something may have changed in one of the ways, as long as some may still be asked for.
    pub fn hidden(&self) -> Vec<usize> {
        let is_hidden = |focus: &usize| match &self.facts[*focus] {
            Known::Perhaps(doubt) => self.doubts > 0 && self.ways_of(doubt) != Ways::NONE,
            _ => false,
        };
        (0..self.facts.len()).filter(is_hidden).collect()
    }

    /// A value whose condition is known, or was known, to give it where its type is asked for.
    pub fn wanted(&mut self) -> Option<usize> {
        let all = 0..self.facts.len();
        let sure = |focus: &usize| matches!(self.facts[*focus], Known::Yes { .. });
        let sure: Vec<usize> = all.clone().filter(sure).collect();
        let hidden = self.hidden();
        let plain = |focus: &usize| matches!(self.facts[*focus], Known::Perhaps(_));
        let plain: Vec<usize> = all.filter(plain).collect();
        let from = if !hidden.is_empty() && (sure.is_empty() || self.rng.chance(60)) {
            hidden
        } else if self.doubts > 0 && !plain.is_empty() && self.rng.chance(8) {
            plain
        } else {
            sure
        };
        (!from.is_empty()).then(|| *self.rng.pick(&from))
    }

    /// The value where its type is asked for.
    pub fn ask(&mut self, focus: usize) -> String {
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let mut vars = place.vars;
        let doubt = match &self.facts[focus] {
            Known::No => Some(Ways::NONE),
            Known::Yes { .. } if place.is_unsure => Some(Ways::NONE),
            Known::Yes { test, .. }
                if *test <= self.ended
                    && vars.iter().any(|var| self.vars[*var].home == Home::State) =>
            {
                Some(Ways::NONE)
            }
            Known::Yes { vars: tested, .. } => {
                vars.extend(tested);
                None
            }
            Known::Perhaps(doubt) => Some(self.ways_of(doubt)),
        };
        match place.twin {
            Some(twin) if doubt.is_none() && self.doubts > 0 && self.rng.chance(50) => {
                let ways = Ways {
                    same_names: true,
                    ..Ways::NONE
                };
                self.ask_for(ty, &twin, vars, Some(ways))
            }
            _ => self.ask_for(ty, &place.text, vars, doubt),
        }
    }

    /// A value where a type is asked for, which depends on these variables. If it is doubtful in a way that isn't wanted, one that fits
    /// stands there.
    pub fn ask_for(
        &mut self,
        ty: usize,
        text: &str,
        vars: Vec<usize>,
        doubt: Option<Ways>,
    ) -> String {
        if let Some(ways) = doubt {
            self.doubts = self.doubts.saturating_sub(1);
            if !self.ways.has(ways) {
                return self.types[ty].certain();
            }
        }
        self.marked(text, vars, doubt)
    }

    /// A call that asks for its type.
    pub fn asked_by_call(&mut self, focus: usize) -> String {
        let ty = self.foci[focus].ty;
        let value = self.ask(focus);
        format!("{}({value})", self.needing(ty))
    }

    /// An expression that changes a variable, if there is one that may be changed here.
    pub fn change(&mut self, gives: Gives) -> Option<String> {
        let var = self.changeable()?;
        let Var {
            name, kind, home, ..
        } = self.vars[var].clone();
        let route = match self.here.route {
            Some(Route::Later) if !self.here.is_async => Route::Member,
            Some(route) => route,
            None if self.is_told(var) => self.hidden_route(),
            None if home == Home::State && self.rng.chance(60) => self.hidden_route(),
            None if home == Home::Field && self.rng.chance(35) => Route::Member,
            None => Route::Direct,
        };
        let function = gives.function().0;
        let plain = self.vars[var].plain().to_string();
        let member = format!("{function}_{plain}()");
        let mut ways = Ways {
            properties: self.layout == Layout::Owner && self.is_told(var),
            ..Ways::NONE
        };
        if matches!(route, Route::Member | Route::Library | Route::Later) {
            let changing = self.changing(var, gives, route == Route::Later);
            ways.other_names = !matches!(changing, Changing::Plain | Changing::Called);
        }
        let text = match route {
            Route::Direct if gives == Gives::Maybe && kind == Kind::List => {
                format!("{name}.pop()")
            }
            Route::Direct if gives == Gives::Maybe && kind == Kind::Map => {
                format!("{name}.remove(\"a\")")
            }
            Route::Direct => {
                let (part, kind) = *self.rng.pick(kind.parts());
                self.changers.insert((kind, gives));
                format!("{name}{part}.{}()", self.changer(kind, gives))
            }
            Route::Member => member,
            Route::Lambda | Route::Service => {
                let (act, is_named) = self.acting(var);
                ways.handed_on = is_named;
                let runner = match route {
                    Route::Lambda => gives.runner(),
                    _ => gives.seller(),
                };
                format!("{runner}({act})")
            }
            Route::Held => {
                let (act, _) = self.acting(var);
                ways.handed_on = true;
                let call = match self.rng.below(3) {
                    0 => format!("Acts({act}).done()"),
                    1 => format!("Acts({act}).does()"),
                    _ => format!("doing(Acts({act}))"),
                };
                match gives {
                    Gives::Int => call,
                    Gives::Bool => format!("({call} == 1)"),
                    Gives::Maybe => format!("some({call} - 1)"),
                }
            }
            Route::Library => match gives {
                Gives::Int => format!("[1].map(_ => {member}).count"),
                Gives::Bool => format!("[1].all(_ => {member})"),
                Gives::Maybe => format!("[1].map(_ => {member} ?? 1).first"),
            },
            Route::Later => format!("(await {function}_{plain}_later())"),
        };
        self.effect(var, ways);
        Some(text)
    }

    /// How a function of the component or struct changes a variable, which it does everywhere in the same way.
    fn changing(&mut self, var: usize, gives: Gives, is_later: bool) -> Changing {
        if let Some(changing) = self.setters.get(&(var, gives, is_later)) {
            return *changing;
        }
        let others = u32::from(self.vars[var].home == Home::State);
        // A function of the module that changes a service is one that the checker has to follow by its name.
        let named = if self.is_in_depot(var) { 5 } else { others };
        let changing = match self.rng.weighted([4, others, others, named, others]) {
            0 => Changing::Plain,
            1 => Changing::Called,
            2 => Changing::Lambda,
            3 => Changing::Named,
            _ => Changing::Handed,
        };
        if !matches!(changing, Changing::Plain | Changing::Lambda) {
            self.clears.insert(var);
        }
        self.setters.insert((var, gives, is_later), changing);
        changing
    }

    /// A function value that changes a state, and whether it is given by a name.
    fn acting(&mut self, var: usize) -> (String, bool) {
        let roll = self.rng.below(5);
        if roll == 0 {
            return (self.clearing(var), true);
        }
        let lambda = format!("() => {{ {} }}", self.spoiling(var));
        if roll > 1 {
            return (lambda, false);
        }
        let act = self.fresh("act");
        self.head(&format!("let {act} = {lambda}"));
        (act, true)
    }

    /// A way to change a state whose text assigns nothing.
    pub fn hidden_route(&mut self) -> Route {
        // A property changes only while the function waits.
        let often = if self.layout == Layout::Owner { 12 } else { 1 };
        let later = if self.here.is_async { often } else { 0 };
        let member = if self.layout == Layout::Depot { 6 } else { 2 };
        match self.rng.weighted([member, 1, 3, 3, 3, later]) {
            0 => Route::Member,
            1 => Route::Lambda,
            2 => Route::Service,
            3 => Route::Library,
            4 => Route::Held,
            _ => Route::Later,
        }
    }

    /// A call has changed a variable. If it isn't one of the function, the call may have changed all others of its home too.
    pub fn effect(&mut self, var: usize, ways: Ways) {
        let home = self.vars[var].home;
        self.changed(var, ways);
        for other in 0..self.vars.len() {
            if other != var && home != Home::Local && self.vars[other].home == home {
                self.changed(other, Ways::NONE);
            }
        }
    }
}
