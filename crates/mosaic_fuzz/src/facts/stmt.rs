//! Writing statements.

use super::Ways;
use super::expr::{Gives, Route};
use super::known::{Doubt, Facts, Known, joined};
use super::places::{Base, Home, Kind, Place, Refined, SAFE, Var};
use super::write::{Focus, Writer};

/// How a block was left: whether its end is never reached, and what is known there.
type End = (bool, Facts);

/// A `for` that is ready but for its body: its first line, and what is known about the number of a round.
type Rounds = (String, Vec<(Focus, Known)>);

impl Writer {
    /// Writes the body of the function.
    pub fn body(&mut self) {
        self.block(self.left.into(), self.left.into());
    }

    /// Writes the statements of a block. Says whether its end is never reached.
    fn block(&mut self, least: i64, most: i64) -> bool {
        let names = (self.foci.len(), self.flags.len(), self.readers.len());
        let around = std::mem::take(&mut self.deferred);
        let start = self.line_start();
        self.indent += 1;
        let mut leaves = false;
        for _ in 0..self.rng.range(least, most) {
            if self.left == 0 || leaves {
                break;
            }
            self.left -= 1;
            leaves = self.apart(Self::statement);
        }
        self.indent -= 1;
        let deferred = std::mem::replace(&mut self.deferred, around);
        // The checker of today takes what a `defer` assigns for something that changes all states and fields.
        if self.written_since(start).contains("defer {") {
            self.may_refuse(Home::State);
            self.may_refuse(Home::Field);
        }
        for (var, ways) in deferred {
            self.apart(|w| w.effect(var, ways));
        }
        self.foci.truncate(names.0);
        self.facts.truncate(names.0);
        self.flags.truncate(names.1);
        self.readers.truncate(names.2);
        leaves
    }

    /// Writes one statement. Says whether what follows is never reached.
    fn statement(&mut self) -> bool {
        let is_sure = self.facts.iter().any(|k| matches!(k, Known::Yes { .. }));
        let asks = match (self.hidden().is_empty(), is_sure || self.doubts > 0) {
            (false, _) => 20,
            (true, may_ask) => 9 * u32::from(may_ask),
        };
        let leaves = u32::from(self.here.can_leave);
        // A program soon has something that is known.
        let guards = if is_sure { 5 } else { 12 };
        let is_nested = u32::from(self.indent > self.top);
        // A block with effects of its own ends what is known about states, so a loop has to foresee it.
        let is_foreseen =
            self.here.route != Some(Route::Direct) && self.here.may_change != Some(None);
        let runs = u32::from(self.home == Home::State && is_foreseen);
        let blocks = u32::from(self.indent < self.top + 3);
        let has_floats = self.types.iter().any(|ty| ty.base == Base::Float);
        match self.rng.weighted([
            asks,
            guards * leaves,
            if is_sure { 3 } else { 1 },
            3,
            2,
            2,
            5,
            leaves * is_nested,
            6 * blocks,
            8 * blocks,
            3 * blocks,
            3 * blocks,
            4 * blocks * is_nested,
            2 * runs * blocks,
            blocks,
            if has_floats { 3 } else { 1 },
        ]) {
            0 => return self.ask_for_type(),
            1 => self.guard(),
            2 => self.change_something(),
            3 => self.assign_good(),
            4 => self.name_value(),
            5 => {
                let condition = self.condition(2);
                let name = self.fresh("ok");
                self.line(&format!("let {name} = {}", condition.text));
                self.named(name, condition);
            }
            6 => {
                let text = self.int(3);
                self.line(&format!("let _ = {text}"));
            }
            7 => {
                self.leave();
                return true;
            }
            8 => return self.branch(),
            9 => self.looped(),
            10 => return self.matched(),
            11 => return self.if_let(),
            12 => self.deferred(),
            13 => self.called_block(),
            14 => return self.shadowed(),
            _ => self.clamped(),
        }
        false
    }

    /// Leaves the function or a round of a loop.
    fn leave(&mut self) {
        let text = match self.rng.below(3) {
            0 if self.here.loops > 0 => "break".to_string(),
            1 if self.here.loops > 0 => "continue".to_string(),
            _ => self.here.leave.clone(),
        };
        self.line(&text);
    }

    /// Writes something with one more step in front of it.
    fn within<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.indent += 1;
        let written = write(self);
        self.indent -= 1;
        written
    }

    /// Gives a value to something with a refinement type, in one of the ways to do that.
    fn ask_for_type(&mut self) -> bool {
        let Some(focus) = self.wanted() else {
            let text = self.int(1);
            self.line(&format!("let _ = {text}"));
            return false;
        };
        let ty = self.foci[focus].ty;
        let name = self.type_name(ty);
        if self.returns == Some(ty) && !self.here.is_lambda && self.here.can_leave {
            let value = self.ask(focus);
            self.line(&format!("return {value}"));
            return true;
        }
        if let Some((var, place)) = self.taker(ty)
            && self.rng.chance(50)
        {
            let value = self.ask(focus);
            self.line(&format!("{place} = {value}"));
            self.assigned(var);
            return false;
        }
        let text = match self.rng.below(11) {
            0 => format!("let _: {name} = {}", self.ask(focus)),
            1 => format!("let _: {name}? = {}", self.ask(focus)),
            2 => format!("let _: List<{name}> = [{}]", self.ask(focus)),
            3 => format!("let _: Map<string, {name}> = [\"a\": {}]", self.ask(focus)),
            4 => format!("let _: (int, {name}) = (1, {})", self.ask(focus)),
            5 => {
                self.boxes.insert(ty);
                format!("let _ = Box{ty}(1, {})", self.ask(focus))
            }
            6 if self.home == Home::State || !self.here.is_lambda => {
                self.kept.insert(ty);
                let value = self.ask(focus);
                self.kept_changed();
                format!("kept{ty} = {value}")
            }
            7 => {
                let call = self.in_lambda(|w| match w.wanted() {
                    Some(focus) => w.asked_by_call(focus),
                    None => w.number(),
                });
                format!("let _ = [1, 2].map(_ => {call})")
            }
            8 if self.doubts > 0 && self.types[ty].base == Base::Int => {
                format!("let _: {name} = {}", self.grown(ty))
            }
            _ => format!("let _ = {}", self.asked_by_call(focus)),
        };
        self.line(&text);
        false
    }

    /// A state got a value that isn't one of the variables. For the checker of today a computed value may read any state, so nothing is
    /// known about it any more.
    fn kept_changed(&mut self) {
        let all = self.all_at(Home::State);
        if self.home != Home::State || all.is_empty() {
            return;
        }
        self.calls += 1;
        for known in &mut self.facts {
            if matches!(known, Known::Yes { vars, .. } if *vars == all) {
                *known = Known::Perhaps(Doubt::default());
            }
        }
    }

    /// A variable with a part whose own refinement type takes all values of this one, and that part.
    fn taker(&self, ty: usize) -> Option<(usize, String)> {
        let is_safe = |var: &usize| self.vars[*var].kind == Kind::Safe && self.is_changeable(*var);
        let var = (0..self.vars.len()).find(is_safe)?;
        let ty = self.types[ty];
        let takes = |part: &&(&str, Base, [i64; 2])| {
            let (_, base, [first, last]) = **part;
            base == ty.base && ty.first >= Some(first) && ty.last.is_some_and(|n| n <= last)
        };
        let (part, ..) = SAFE.iter().find(takes)?;
        (!self.is_hiding()).then(|| (var, format!("{}{part}", self.vars[var].name)))
    }

    /// Brings any value between the ends of a type.
    fn clamped(&mut self) {
        let is_float = |ty: &usize| self.types[*ty].base == Base::Float;
        let floats: Vec<usize> = (0..self.types.len()).filter(is_float).collect();
        let ty = if floats.is_empty() || self.rng.chance(30) {
            self.rng.below(self.types.len())
        } else {
            *self.rng.pick(&floats)
        };
        let (name, refined) = (self.type_name(ty), self.types[ty]);
        // Nothing divided by nothing is a float that isn't a number. Only an upper end brings it into the type.
        let is_none = refined.base == Base::Float && self.rng.chance(50);
        let is_open = is_none && (refined.last.is_none() || refined.is_in_two);
        let value = match refined.base {
            Base::Int => self.int(1),
            Base::Float if is_none => "real(0) / real(0)".to_string(),
            Base::Float => format!("real({})", self.number()),
            Base::Char => format!("letter({})", self.number()),
            Base::List | Base::Stock => refined.certain(),
        };
        let text = match refined.base {
            Base::List | Base::Stock => value,
            _ if refined.is_in_two => format!("{name}.clamp({name}Wide.clamp({value}))"),
            _ => format!("{name}.clamp({value})"),
        };
        let ways = Ways {
            clamps: true,
            ..Ways::NONE
        };
        let vars = self.read_in(&text);
        let value = self.ask_for(ty, &text, vars, is_open.then_some(ways));
        self.line(&format!("let _: {name} = {value}"));
    }

    /// What a function of a trait gives, which has the refinement type because its base does.
    fn grown(&mut self, ty: usize) -> String {
        self.kept.insert(ty);
        let name = format!("grown_{}", self.seed);
        self.grows = true;
        let ways = Ways {
            traits: true,
            ..Ways::NONE
        };
        self.ask_for(ty, &format!("kept{ty}.{name}()"), Vec::new(), Some(ways))
    }

    /// Goes on after two ways, of which some leave.
    fn meet(&mut self, one: End, leaves: bool) -> bool {
        match (one.0, leaves) {
            (true, false) => {}
            (false, true) => self.facts = one.1,
            _ => self.facts = joined(&one.1, &self.facts),
        }
        one.0 && leaves
    }

    fn branch(&mut self) -> bool {
        let condition = self.deciding(|w| w.condition(2));
        self.line(&format!("if {} {{", condition.text));
        self.facts = condition.yes;
        let leaves = self.block(1, 3);
        let first = (leaves, std::mem::replace(&mut self.facts, condition.no));
        let leaves = self.rng.chance(50) && {
            self.line("} else {");
            self.block(1, 3)
        };
        self.line("}");
        self.meet(first, leaves)
    }

    /// Leaves if a condition holds, so that the opposite is known afterwards.
    fn guard(&mut self) {
        let condition = self.deciding(|w| w.condition(2));
        let count = |facts: &Facts| {
            let known = facts.iter().filter(|k| matches!(k, Known::Yes { .. }));
            known.count()
        };
        let condition = if count(&condition.yes) > count(&condition.no) {
            condition.negated()
        } else {
            condition
        };
        self.line(&format!("if {} {{", condition.text));
        self.within(Self::leave);
        self.line("}");
        self.facts = condition.no;
    }

    /// Changes a variable in a statement of its own.
    fn change_something(&mut self) {
        let Some(var) = self.changeable() else {
            let text = self.int(1);
            return self.line(&format!("let _ = {text}"));
        };
        let is_state = self.vars[var].home == Home::State;
        if is_state && self.here.route != Some(Route::Direct) && self.rng.chance(15) {
            return self.change_by_value(var);
        }
        if self.rng.chance(6) {
            let quantified = self.quantified(1, Some(var));
            self.facts = quantified.yes;
            return self.line(&format!("let _ = {}", quantified.text));
        }
        if self.is_hiding() || self.rng.chance(30) {
            let gives = *self.rng.pick(&Gives::ALL);
            let text = self.change(gives).unwrap_or_else(|| self.number());
            return self.line(&format!("let _ = {text}"));
        }
        let Var { name, kind, .. } = self.vars[var].clone();
        let (part, kind) = if self.rng.chance(50) {
            *self.rng.pick(kind.parts())
        } else {
            ("", kind)
        };
        let text = match (kind, self.rng.below(4)) {
            (Kind::Int, 0) => format!("{name}{part} += {}", self.rng.range(1, 90)),
            (Kind::Int, 1) => format!("{name}{part} = {name}{part} - 7"),
            (Kind::List, 0) => format!("{name}{part}.pop()"),
            (Kind::Map, 0) => format!("{name}[\"a\"] = {}", self.spoil(Kind::Int)),
            _ => format!("{name}{part} = {}", self.spoil(kind)),
        };
        self.line(&text);
        self.assigned(var);
    }

    /// A function value changes a state, and is called by a name that the same block or loop declares. The checker collects what a loop
    /// changes before it knows such a name.
    fn change_by_value(&mut self, var: usize) {
        let Var { name, kind, .. } = self.vars[var].clone();
        let (act, value) = (self.fresh("act"), self.spoil(kind));
        let lambda = format!("() => {{ {name} = {value} }}");
        let mut ways = Ways::NONE;
        if self.rng.chance(50) {
            self.line(&format!("let {act}: () -> void = {lambda}"));
            self.line(&format!("{act}()"));
        } else {
            self.line(&format!("let all_{act}: List<() -> void> = [{lambda}]"));
            self.line(&format!("for {act} in all_{act} {{ {act}() }}"));
            ways.hidden_in_loops = true;
        }
        self.effect(var, ways);
    }

    /// An assignment has changed a variable. A field is a part of `self`, so it changes with all others.
    fn assigned(&mut self, var: usize) {
        if self.vars[var].home == Home::Field {
            self.effect(var, Ways::NONE);
        } else {
            self.changed(var, Ways::NONE);
        }
    }

    /// Gives a place a value that fits.
    fn assign_good(&mut self) {
        let foci = (0..self.foci.len()).filter(|focus| {
            let place = &self.foci[*focus].place;
            place.is_target && place.vars.iter().all(|var| self.is_changeable(*var))
        });
        let foci: Vec<usize> = foci.collect();
        if foci.is_empty() || self.is_hiding() {
            return self.change_something();
        }
        let own = foci
            .iter()
            .filter(|focus| self.foci[**focus].place.is_own_index);
        let own: Vec<usize> = own.copied().collect();
        let focus = if own.is_empty() || self.rng.chance(50) {
            *self.rng.pick(&foci)
        } else {
            *self.rng.pick(&own)
        };
        let ty = self.types[self.foci[focus].ty];
        let place = self.foci[focus].place.clone();
        let mut good = || {
            // Where the place moves to is in the list then.
            let is_near = place.is_own_index && ty.fits(1) && self.rng.chance(70);
            let n = if is_near { 1 } else { ty.good(&mut self.rng) };
            ty.value(place.within.map_or(n, |[first, last]| n.clamp(first, last)))
        };
        let [good, other] = [good(), good()];
        // The two numbers of a component are properties, which end what is known with them when a state changes.
        let value = if self.home != Home::State && self.rng.chance(20) {
            format!("if {} > 3 {{ {good} }} else {{ {other} }}", self.number())
        } else {
            good
        };
        self.line(&format!("{} = {value}", place.text));
        for var in place.vars {
            self.assigned(var);
        }
        if place.is_own_index {
            self.facts[focus] = Known::Perhaps(Doubt::of(Ways {
                own_index: true,
                ..Ways::NONE
            }));
        } else if matches!(ty.base, Base::List | Base::Stock) {
            // Nothing says how many values a list has, or what is in the fields of a struct.
            self.fails(focus);
        } else {
            self.holds(focus);
        }
    }

    /// What a loop changes may have changed already when its body begins.
    fn looped(&mut self) {
        let may = self.changeable().filter(|_| self.rng.chance(85));
        let is_state = may.is_some_and(|var| self.vars[var].home == Home::State);
        let route = match self.here.route {
            Some(route) => route,
            None if is_state && self.rng.chance(70) => self.hidden_route(),
            None => Route::Direct,
        };
        // The ends of a `for` are evaluated once, before its body.
        let changes_list = may.is_some_and(|var| self.vars[var].kind == Kind::List);
        let rounds = match self.rng.below(6) {
            0 if changes_list => Some(self.enumerated(may)),
            0 | 1 => None,
            2 | 3 => Some(self.enumerated(may)),
            _ => Some(self.range(may)),
        };
        let here = self.here.clone();
        self.here.may_change = Some(may);
        self.here.route = may.map(|_| route);
        self.here.loops += 1;
        let names = self.foci.len();
        let (mut line, ask) = (self.line_start(), self.asks.len());
        if let Some(var) = may {
            let ways = Ways {
                hidden_in_loops: route != Route::Direct,
                ..Ways::NONE
            };
            self.apart(|w| w.effect(var, ways));
        }
        let mut after = self.facts.clone();
        match rounds {
            Some((head, foci)) => {
                self.line(&head);
                for (focus, known) in foci {
                    self.foci.push(focus);
                    self.facts.push(known);
                }
            }
            None => {
                let count = self.fresh("round");
                let condition = self.deciding(|w| w.condition(2)).in_parentheses();
                self.line(&format!("var {count} = 0"));
                line = self.line_start();
                self.line(&format!("while {count} < 3 && {} {{", condition.text));
                self.line(&format!("  {count} += 1"));
                self.facts = condition.yes;
                after = joined(&after, &condition.no);
            }
        }
        let count = |w: &Self| may.map(|var| w.vars[var].changes);
        let before = count(self);
        // What may have changed is asked for before something tests it again.
        let asks = !self.hidden().is_empty() && self.rng.chance(70);
        let leaves = asks && self.within(|w| w.apart(Self::ask_for_type));
        let leaves = leaves || self.block(1, 4);
        if !leaves && before.is_some() && before == count(self) {
            self.within(|w| w.apart(Self::change_something));
        }
        self.line("}");
        self.here = here;
        self.foci.truncate(names);
        self.facts = after;
        self.may_refuse_in_loop(line, ask);
    }

    /// `for i in lower..upper {`
    fn range(&mut self, may: Option<usize>) -> Rounds {
        let i = self.fresh("i");
        // Most loops have some rounds.
        let lower = if self.rng.chance(50) {
            Place::new(self.rng.below(2).to_string(), Base::Int, Vec::new())
        } else {
            self.end(may)
        };
        let before = self.changes_in(&lower.vars);
        let upper = if self.rng.chance(25) {
            Err(self.int(1))
        } else {
            Ok(self.end(may))
        };
        let is_open = self.rng.chance(40);
        let text = match &upper {
            Ok(place) => &place.text,
            Err(text) => text,
        };
        let sign = if is_open { "..<" } else { ".." };
        let head = format!("for {i} in {}{sign}{text} {{", lower.text);
        let is_changed = before != self.changes_in(&lower.vars);
        let from_lower = lower.read_by(|lower| format!("({i} - {lower})"));
        let mut foci = vec![self.counted(from_lower, 0, may, is_changed)];
        if let Ok(upper) = upper {
            let to_upper = upper.read_by(|upper| format!("({upper} - {i})"));
            foci.push(self.counted(to_upper, i64::from(is_open), may, false));
        }
        (head, foci)
    }

    /// Something that a range can end with, often made of what the loop changes.
    fn end(&mut self, may: Option<usize>) -> Place {
        let places = self.foci.iter().map(|focus| &focus.place);
        // A range that begins with a refinement type also ends with it.
        let is_end =
            |place: &&Place| place.base == Base::Int && place.is_same && place.within.is_none();
        let places = places.filter(is_end);
        let places: Vec<&Place> = places.collect();
        let is_changing = |place: &&&Place| may.is_some_and(|may| place.vars.contains(&may));
        let changing: Vec<&Place> = places.iter().filter(is_changing).copied().collect();
        if !changing.is_empty() && self.rng.chance(60) {
            return (*self.rng.pick(&changing)).clone();
        }
        if places.is_empty() || self.rng.chance(25) {
            let number = self.rng.range(1, 3).to_string();
            return Place::new(number, Base::Int, Vec::new());
        }
        (*self.rng.pick(&places)).clone()
    }

    /// `for (i, _) in xs.enumerated() {`
    fn enumerated(&mut self, may: Option<usize>) -> Rounds {
        let is_list = |var: &usize| self.vars[*var].kind == Kind::List;
        let mut lists = may.into_iter().chain(0..self.vars.len());
        let Some(list) = lists.find(is_list) else {
            return self.range(may);
        };
        let (i, xs) = (self.fresh("i"), self.vars[list].name.clone());
        let left = Place::new(xs.clone(), Base::Int, vec![list]);
        let left = left.read_by(|xs| format!("({xs}.count - {i})"));
        let own = Place::new(i.clone(), Base::Int, Vec::new());
        let foci = vec![
            self.counted(left, 1, may, false),
            self.counted(own.read_by(str::to_string), 0, may, false),
        ];
        (format!("for ({i}, _) in {xs}.enumerated() {{"), foci)
    }

    /// A number in a round that is at least `first`, as long as what it is made of doesn't change.
    fn counted(
        &mut self,
        place: Place,
        first: i64,
        may: Option<usize>,
        is_changed: bool,
    ) -> (Focus, Known) {
        let homes = |var: usize| self.vars[var].home;
        let is_state = |var: usize| homes(var) == Home::State;
        // Who changes one state may change all.
        let may_end = may.is_some_and(|may| {
            let mut vars = place.vars.iter();
            vars.any(|var| is_state(may) && is_state(*var))
        });
        let is_changed = is_changed || may.is_some_and(|may| place.vars.contains(&may));
        let ty = self.type_of(Refined {
            base: Base::Int,
            first: Some(first),
            last: None,
            is_in_two: false,
        });
        let known = if is_changed || may_end {
            Known::Perhaps(Doubt::of(Ways {
                ends_of_loops: is_changed,
                ..Ways::NONE
            }))
        } else {
            self.just_known(place.vars.clone())
        };
        let focus = Focus {
            place,
            ty,
            name_of: None,
            is_old: false,
        };
        (focus, known)
    }

    fn matched(&mut self) -> bool {
        let foci = (0..self.foci.len()).filter(|focus| {
            let ty = self.types[self.foci[*focus].ty];
            ty.range().is_some() && !matches!(ty.base, Base::List | Base::Stock)
        });
        let foci: Vec<usize> = foci.collect();
        if foci.is_empty() {
            return self.branch();
        }
        let focus = *self.rng.pick(&foci);
        let range = self.types[self.foci[focus].ty].range().unwrap_or_default();
        let place = self.foci[focus].place.clone();
        // The value is read before what stands beside it and before the guards, which can change it.
        let count = self.changes_of(focus);
        let (subject, pattern) = if self.rng.chance(40) {
            let other = self.deciding(|w| w.int(1));
            (
                format!("({}, {other})", place.text),
                format!("({range}, _)"),
            )
        } else {
            (place.text, range)
        };
        let same_expression = count != self.changes_of(focus);
        self.line(&format!("match {subject} {{"));
        self.indent += 1;
        let mut ends: Vec<End> = Vec::new();
        if self.rng.chance(40) {
            let before = self.facts.clone();
            let guard = self.apart(|w| w.deciding(|w| w.condition(1)));
            self.line(&format!("case _ if {} {{", guard.text));
            self.facts = guard.yes;
            let leaves = self.block(1, 2);
            self.line("}");
            // The specification doesn't say that the opposite of a guard is known in the arms after it.
            let no = guard.no.into_iter().zip(&before);
            let no = no.map(|(no, before)| match no {
                Known::Yes { .. } if no != *before => Known::Perhaps(Doubt::default()),
                no => no,
            });
            ends.push((leaves, std::mem::replace(&mut self.facts, no.collect())));
        }
        let conditions = !same_expression && count != self.changes_of(focus);
        let mut others = self.facts.clone();
        if !place.is_same {
            self.fails(focus);
        } else if (same_expression || conditions) && !self.is_certain(focus) {
            self.facts[focus] = Known::Perhaps(Doubt::of(Ways {
                same_expression,
                conditions,
                ..Ways::NONE
            }));
        } else {
            self.holds(focus);
        }
        if others[focus] == Known::No {
            others[focus] = Known::Perhaps(Doubt::default());
        }
        self.line(&format!("case {pattern} {{"));
        let leaves = self.block(1, 3);
        self.line("}");
        ends.push((leaves, std::mem::replace(&mut self.facts, others)));
        self.line("case _ {");
        let mut leaves = self.block(1, 2);
        self.line("}");
        self.indent -= 1;
        self.line("}");
        for end in ends {
            leaves = self.meet(end, leaves);
        }
        leaves
    }

    fn if_let(&mut self) -> bool {
        let value = self.deciding(|w| w.maybe(2));
        let name = self.fresh("found");
        if self.here.can_leave && self.rng.chance(40) {
            self.line(&format!("let {name} = {value} else {{"));
            self.within(Self::leave);
            self.line("}");
            self.line(&format!("let _ = {name}"));
            return false;
        }
        let none = self.facts.clone();
        self.line(&format!("if let {name} = {value} {{"));
        self.line(&format!("  let _ = {name}"));
        let leaves = self.block(1, 3);
        let first = (leaves, std::mem::replace(&mut self.facts, none));
        self.line("} else {");
        let leaves = self.block(1, 3);
        self.line("}");
        self.meet(first, leaves)
    }

    /// Gives a value a name, which stands for it as long as nothing in it changes.
    fn name_value(&mut self) {
        let focus = self.rng.below(self.foci.len());
        let name = self.fresh("same");
        let Focus { place, ty, .. } = self.foci[focus].clone();
        let mut known = self.facts[focus].clone();
        let all: Vec<usize> = (0..self.vars.len()).collect();
        let before = (self.changes_in(&all), self.changes_of(focus));
        let text = match self.rng.below(5) {
            0 | 1 => format!("let ({name}, _) = ({}, {})", place.text, self.beside()),
            2 if place.base == Base::Int => {
                format!("let {name} = {} + {} * 0", place.text, self.beside())
            }
            _ => format!("let {name} = {}", place.text),
        };
        self.line(&text);
        // The specification says what a name stands for only if its expression changes nothing.
        let is_pure = before.0 == self.changes_in(&all);
        let is_old = before.1 != self.changes_of(focus);
        if !is_pure && matches!(known, Known::Yes { .. }) {
            known = Known::Perhaps(Doubt::default());
        }
        let name = Place::new(name, place.base, Vec::new());
        self.foci.push(Focus {
            place: name.read_by(str::to_string),
            ty,
            name_of: (place.is_same && (is_pure || is_old))
                .then(|| (focus, self.changes_of(focus))),
            is_old,
        });
        self.facts.push(known);
    }

    /// A number that is evaluated after what stands before it, and often changes something.
    fn beside(&mut self) -> String {
        let change = if self.rng.chance(60) {
            self.change(Gives::Int)
        } else {
            None
        };
        change.unwrap_or_else(|| self.int(1))
    }

    /// `defer { … }`, which runs at the end of the block around it.
    fn deferred(&mut self) {
        let (facts, here) = (self.facts.clone(), self.here.clone());
        // It runs at another time, when nothing is known.
        let flags = std::mem::take(&mut self.flags);
        for focus in 0..self.foci.len() {
            self.doubt(focus, Ways::NONE);
        }
        self.here.can_leave = false;
        self.here.is_async = false;
        let route = match here.route {
            Some(route) => route,
            None if self.home == Home::State && self.rng.chance(70) => self.hidden_route(),
            None => Route::Direct,
        };
        self.here.route = Some(route);
        self.here.loops = 0;
        let changes = |w: &Self| -> Vec<u32> { w.vars.iter().map(|var| var.changes).collect() };
        let before = changes(self);
        self.line("defer {");
        self.block(1, 2);
        self.within(|w| w.apart(Self::change_something));
        self.line("}");
        self.here = here;
        self.facts = facts;
        self.flags = flags;
        let ways = Ways {
            hidden_in_loops: route != Route::Direct,
            ..Ways::NONE
        };
        for (var, (before, now)) in before.into_iter().zip(changes(self)).enumerate() {
            if before != now {
                self.deferred.push((var, ways));
            }
        }
    }

    /// Runs a block as a lambda with effects.
    fn called_block(&mut self) {
        let (facts, here) = (self.facts.clone(), self.here.clone());
        self.forget_all_at(Home::State);
        self.here.is_lambda = true;
        self.here.is_async = false;
        self.here.route = None;
        self.here.loops = 0;
        self.here.leave = "return".to_string();
        self.here.can_leave = true;
        let run = *self.rng.pick(&["run", "shop.sell"]);
        self.line(&format!("let _ = {run}(() => {{"));
        self.block(1, 3);
        self.line("})");
        self.here = here;
        self.facts = facts;
        for var in 0..self.vars.len() {
            if self.vars[var].home == Home::State {
                self.changed(var, Ways::NONE);
            }
        }
    }

    /// Gives the name of a variable to another value in a block.
    fn shadowed(&mut self) -> bool {
        let locals = (0..self.vars.len()).filter(|var| self.vars[*var].home == Home::Local);
        let locals: Vec<usize> = locals.filter(|var| !self.shadows.contains(var)).collect();
        if locals.is_empty() {
            return self.branch();
        }
        let var = *self.rng.pick(&locals);
        let condition = self.deciding(|w| w.condition(1));
        self.line(&format!("if {} {{", condition.text));
        let Var { name, kind, .. } = self.vars[var].clone();
        let value = self.spoil(kind);
        let ty = kind.type_name();
        self.line(&format!("  let {name}: {ty} = {value}"));
        self.facts = condition.yes.clone();
        self.apart(|w| w.changed(var, Ways::NONE));
        self.shadows.push(var);
        let leaves = self.block(1, 3);
        self.shadows.pop();
        self.line("}");
        for (focus, known) in condition.yes.into_iter().enumerate() {
            if self.foci[focus].place.vars.contains(&var) {
                self.facts[focus] = known;
            }
        }
        let end = (leaves, std::mem::replace(&mut self.facts, condition.no));
        self.meet(end, false)
    }
}
