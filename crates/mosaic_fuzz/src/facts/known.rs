//! What is known about a value at one point of a program, after the section "What is known" of the specification.

use super::Ways;
use super::places::Home;
use super::write::Writer;

/// Whether a condition holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Known {
    /// Nothing has tested it.
    No,
    /// It holds since the test or assignment with this number, which stands in this expression, and as long as nothing changes these
    /// variables of what was tested.
    Yes {
        test: u32,
        expression: u32,
        vars: Vec<usize>,
    },
    /// It has held somewhere, but nothing says that it does here.
    Perhaps(Doubt),
}

/// Why a condition may not hold any more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Doubt {
    ways: Ways,
    /// The expressions in which something may have changed, and whether that was in a condition or in another part that doesn't always
    /// run. Which way that is depends on where the value is asked for.
    changes: Vec<(u32, bool)>,
}

impl Doubt {
    /// It may have changed in these ways.
    pub fn of(ways: Ways) -> Self {
        Self {
            ways,
            changes: Vec::new(),
        }
    }
}

/// What is known about each value that the program asks for.
pub(super) type Facts = Vec<Known>;

/// What is known where two ways through the program meet.
pub(super) fn joined(one: &[Known], other: &[Known]) -> Facts {
    let both = one.iter().zip(other);
    both.map(|(one, other)| match (one, other) {
        (one, other) if one == other => one.clone(),
        (Known::Perhaps(one), Known::Perhaps(other)) => Known::Perhaps(Doubt {
            ways: one.ways.or(other.ways),
            changes: [&one.changes[..], &other.changes[..]].concat(),
        }),
        (Known::Perhaps(doubt), _) | (_, Known::Perhaps(doubt)) => Known::Perhaps(doubt.clone()),
        // It holds on one of the two ways, or since different tests.
        _ => Known::Perhaps(Doubt::default()),
    })
    .collect()
}

impl Writer {
    /// The condition of a value holds from here on, and so it does for all that stand for the same value. If the expression of a name has
    /// changed the value after it was read, they are two different ones, but they look the same.
    pub fn holds(&mut self, focus: usize) {
        self.tests += 1;
        let (value, doubt) = self.stands_for(focus);
        for other in 0..self.foci.len() {
            let (other_value, other_doubt) = self.stands_for(other);
            if other_value != value || self.is_certain(other) {
                continue;
            }
            let mut vars = self.foci[focus].place.vars.clone();
            if other != focus {
                let doubts = [doubt, other_doubt].into_iter().flatten();
                if let Some(ways) = doubts.reduce(Ways::or) {
                    if !matches!(self.facts[other], Known::Yes { .. }) {
                        self.facts[other] = Known::Perhaps(Doubt::of(ways));
                    }
                    continue;
                }
                // It is known only through the value that both stand for.
                vars.extend(&self.foci[value].place.vars);
            }
            self.facts[other] = Known::Yes {
                test: self.tests,
                expression: self.expression,
                vars,
            };
        }
    }

    /// Its test has failed here, or says nothing any more.
    pub fn fails(&mut self, focus: usize) {
        if self.facts[focus] == Known::No {
            self.facts[focus] = Known::Perhaps(Doubt::default());
        }
    }

    /// What a name stands for, as long as nothing in that has changed since. If that isn't sure, says in which ways it may not: the
    /// expression of the name may have changed the value, and in a `defer` the checker of today forgets what names around it stand for.
    fn stands_for(&self, mut focus: usize) -> (usize, Option<Ways>) {
        let mut doubt = None;
        while let Some((of, changes)) = self.foci[focus].name_of
            && changes == self.changes_of(of)
        {
            let is_old = self.foci[focus].is_old;
            if is_old || focus < self.here.outside {
                doubt = Some(Ways {
                    same_expression: is_old || doubt.is_some_and(|ways: Ways| ways.same_expression),
                    ..Ways::NONE
                });
            }
            focus = of;
        }
        (focus, doubt)
    }

    /// How often something may have changed a value in the text so far.
    pub fn changes_of(&self, focus: usize) -> u32 {
        self.changes_in(&self.foci[focus].place.vars)
    }

    /// How often something may have changed one of these variables.
    pub fn changes_in(&self, vars: &[usize]) -> u32 {
        let own: u32 = vars.iter().map(|var| self.vars[*var].changes).sum();
        let is_local = |var: &usize| self.vars[*var].home == Home::Local;
        let calls = if vars.iter().all(is_local) {
            0
        } else {
            self.calls
        };
        own + calls
    }

    /// The variables that an expression reads, also by the names of other things.
    pub fn read_in(&self, text: &str) -> Vec<usize> {
        let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
        let mut vars = Vec::new();
        for word in words {
            vars.extend(self.vars.iter().position(|var| var.plain() == word));
            let named = self.readers.iter().filter(|(name, _)| name == word);
            vars.extend(named.flat_map(|(_, vars)| vars));
        }
        vars.sort_unstable();
        vars.dedup();
        vars
    }

    /// Something may have changed a variable here, or in one of these ways.
    pub fn changed(&mut self, var: usize, ways: Ways) {
        self.vars[var].changes += 1;
        self.forget(|changed| changed == var, ways);
    }

    /// Something may have changed these variables. The name of a value keeps it, but not what is known only because the value was tested.
    pub fn forget(&mut self, is_changed: impl Fn(usize) -> bool, ways: Ways) {
        let is_changed = |vars: &[usize]| vars.iter().any(|var| is_changed(*var));
        for focus in 0..self.foci.len() {
            if is_changed(&self.foci[focus].place.vars) {
                self.doubt(focus, ways);
            } else if matches!(&self.facts[focus], Known::Yes { vars, .. } if is_changed(vars)) {
                self.facts[focus] = Known::Perhaps(Doubt::default());
            }
        }
        for ask in &mut self.asks {
            ask.is_early |= ask.whole == self.whole && is_changed(&ask.vars);
        }
    }

    /// Something may have changed a value.
    pub fn doubt(&mut self, focus: usize, mut ways: Ways) {
        if self.is_certain(focus) {
            return;
        }
        let place = &self.foci[focus].place;
        ways.function_values |= place.is_function_value && !place.is_handed_on;
        ways.handed_on |= place.is_handed_on;
        let mut doubt = match &self.facts[focus] {
            Known::No => return,
            Known::Yes { expression, .. } if *expression == self.expression => {
                ways.same_expression = true;
                Doubt::default()
            }
            Known::Yes { .. } => Doubt::default(),
            Known::Perhaps(before) => before.clone(),
        };
        if !ways.same_expression {
            doubt.changes.push((self.expression, self.conditions > 0));
        }
        doubt.ways = doubt.ways.or(ways);
        self.facts[focus] = Known::Perhaps(doubt);
    }

    /// In which ways a value may have changed that is asked for here.
    pub fn ways_of(&self, doubt: &Doubt) -> Ways {
        let mut ways = doubt.ways;
        for (at, is_deciding) in &doubt.changes {
            let is_before = !is_deciding && self.is_inside(self.expression, *at);
            if is_before || self.is_inside(*at, self.expression) {
                ways.arguments = true;
            } else if *is_deciding {
                ways.conditions = true;
            }
        }
        ways
    }

    fn is_inside(&self, mut inner: u32, outer: u32) -> bool {
        while inner != 0 && inner != outer {
            inner = self.parents[inner as usize];
        }
        inner == outer
    }

    /// Writes a part of the expression around it whose facts are its own, such as a branch.
    pub fn part<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let around = self.expression;
        self.parents.push(around);
        self.expression = self.parents.len() as u32 - 1;
        let written = write(self);
        self.expression = around;
        written
    }

    /// Writes something that belongs to no expression around it, such as the statement of a block.
    pub fn apart<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.whole += 1;
        self.alone(write)
    }

    /// Writes a part of an expression that runs at another time, such as the body of a lambda.
    pub fn alone<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let around = std::mem::take(&mut self.expression);
        let conditions = std::mem::take(&mut self.conditions);
        let written = self.part(write);
        self.expression = around;
        self.conditions = conditions;
        written
    }

    /// Writes something that decides what runs, or that doesn't always run.
    pub fn deciding<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        self.conditions += 1;
        let written = write(self);
        self.conditions -= 1;
        written
    }
}
