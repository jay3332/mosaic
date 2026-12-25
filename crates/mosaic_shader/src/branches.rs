//! Keeps NVIDIA's compiler for Vulkan from mixing up old and new values in short branches.
//!
//! The one in driver 580.159.04 turns a short branch into instructions that are skipped one by one. What a variable was before the branch and
//! what it becomes there are then in one register, and the compiler still joins instructions without asking whether a register holds what
//! they need. After `if (d) { s = s + z; y = s + 5; }`, `y` can be `s + z + z + 5`. What follows a `break`, `continue` or `return` is such
//! a branch as well. WebGPU goes through this compiler on Linux.
//!
//! A branch that writes to memory stays a branch, also if it never does and the compiler can't know that. So `mo_keep` writes something under
//! a condition that is never true, and [`keep`] calls it in the branches that are in danger: those where something that changes is computed
//! from something else that changes. A jump takes longer than what the compiler makes of a short branch, so all others stay as they are.

use std::collections::{BTreeMap, BTreeSet};

/// Variables, or parts of them, that something is computed from: `s`, `s.a`, `run.stop`. A position in an array counts as the whole array.
type Reads<'t> = BTreeSet<&'t str>;

/// The members of structures and their types. That of an array is empty.
type Structs<'t> = BTreeMap<&'t str, BTreeMap<&'t str, &'t str>>;

/// A statement, as far as it matters here.
enum Step<'t> {
    /// Declares a variable.
    New(&'t str),
    /// Gives a place a value. The result of a function has the place `return`.
    Set(&'t str, Reads<'t>),
    /// What the condition looks at, and the sides.
    Branch(Reads<'t>, Vec<Block<'t>>),
    Loop(Reads<'t>, Block<'t>),
    /// `return`, or `break` and `continue`, which only leave a loop.
    Leave {
        returns: bool,
    },
}

/// Statements, each with the position behind it.
type Steps<'t> = [(Step<'t>, usize)];

struct Block<'t> {
    /// The position before the first one. The `if` of an `else if` has none, because nothing can be put there.
    start: Option<usize>,
    steps: Vec<(Step<'t>, usize)>,
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The variable that a place belongs to. Each member of `run` counts as one.
fn root(place: &str) -> &str {
    if place.starts_with("run.") {
        return place;
    }
    place.split('.').next().unwrap_or(place)
}

/// Whether one place is the other or a part of it.
fn touch(a: &str, b: &str) -> bool {
    let has = |a: &str, b: &str| {
        b.strip_prefix(a)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    has(a, b) || has(b, a)
}

/// Where the first `end` is that isn't in parentheses.
fn outside(text: &str, end: char) -> Option<usize> {
    let mut depth = 0;
    text.find(|c: char| {
        let found = c == end && depth == 0;
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ => {}
        }
        found
    })
}

/// What an expression, or the head of a loop, looks at.
fn reads(text: &str) -> Reads<'_> {
    let mut all = Reads::new();
    let mut at = 0;
    while let Some(next) = text[at..].find(is_word) {
        let start = at + next;
        let rest = &text[start..];
        let length = rest
            .find(|c: char| !is_word(c) && c != '.')
            .unwrap_or(rest.len());
        let (word, after) = rest.split_at(length);
        at = start + length;
        // Not numbers, functions, types before a name, and what comes after a position in an array.
        let is_place = !word.starts_with(|c: char| c.is_ascii_digit())
            && !text[..start].ends_with('.')
            && !after
                .trim_start()
                .starts_with(|c: char| c == '(' || is_word(c));
        if is_place && !matches!(word, "RUN" | "true" | "false") {
            all.insert(word);
        }
    }
    all
}

/// What the statements of a branch do, also those in branches and loops inside.
#[derive(Default)]
struct Done<'t> {
    new: BTreeSet<&'t str>,
    /// What gets a value, and what that comes from. The conditions around it count too.
    set: Vec<(&'t str, Reads<'t>)>,
    /// What the conditions look at.
    looks: Vec<Reads<'t>>,
}

impl<'t> Done<'t> {
    fn add(&mut self, steps: &Steps<'t>, around: &Reads<'t>) {
        for (step, _) in steps {
            match step {
                Step::New(name) => {
                    self.new.insert(name);
                }
                Step::Set(place, from) => self.set.push((place, from | around)),
                Step::Branch(looks, sides) => {
                    self.looks.push(looks.clone());
                    for side in sides {
                        self.add(&side.steps, &(around | looks));
                    }
                }
                Step::Loop(looks, body) => {
                    self.looks.push(looks.clone());
                    self.add(&body.steps, &(around | looks));
                }
                Step::Leave { .. } => {}
            }
        }
    }

    fn of(sides: &[&Steps<'t>]) -> Self {
        let mut done = Self::default();
        for side in sides {
            done.add(side, &Reads::new());
        }
        done
    }

    /// What has another value afterwards. Variables of the branch itself are gone then.
    fn changes(&self) -> BTreeSet<&'t str> {
        let places = self.set.iter().map(|(place, _)| *place);
        places.filter(|p| !self.new.contains(root(p))).collect()
    }
}

/// Whether what follows is only done sometimes.
fn leaves(steps: &Steps, in_loop: bool) -> bool {
    steps.iter().any(|(step, _)| match step {
        Step::Branch(_, sides) => sides.iter().any(|side| leaves(&side.steps, in_loop)),
        Step::Loop(_, body) => leaves(&body.steps, true),
        Step::Leave { returns } => *returns || !in_loop,
        Step::New(_) | Step::Set(..) => false,
    })
}

/// Reads functions in the dialect, one after the other.
struct Reader<'t> {
    text: &'t str,
    at: usize,
    structs: Structs<'t>,
    /// Types of the variables of this function.
    types: BTreeMap<&'t str, &'t str>,
    /// What each of them is computed from, anywhere in the function.
    from: BTreeMap<&'t str, Reads<'t>>,
    /// Positions for `mo_keep();`.
    found: Vec<usize>,
}

impl<'t> Reader<'t> {
    /// Goes to what comes after spaces and comments.
    fn skip(&mut self) {
        loop {
            let rest = self.text[self.at..].trim_start();
            self.at = self.text.len() - rest.len();
            if !rest.starts_with("//") {
                return;
            }
            self.at += rest.find('\n').unwrap_or(rest.len());
        }
    }

    /// Goes behind `what` if that comes next.
    fn takes(&mut self, what: &str) -> bool {
        let rest = self.text[self.at..].trim_start();
        match rest.strip_prefix(what) {
            Some(after) if !(what.ends_with(is_word) && after.starts_with(is_word)) => {
                self.at = self.text.len() - after.len();
                true
            }
            _ => false,
        }
    }

    /// Goes behind the next `end` that isn't in parentheses, and gives what is before it.
    fn until(&mut self, end: char) -> &'t str {
        let rest = &self.text[self.at..];
        let length = outside(rest, end).expect("statements and parentheses have an end");
        self.at += length + end.len_utf8();
        rest[..length].trim()
    }

    /// Structures and functions, up to the end.
    fn all(&mut self) {
        loop {
            self.skip();
            if self.at == self.text.len() {
                return;
            }
            if self.takes("struct") {
                let name = self.until('{');
                let members = self.until('}').split(';').filter_map(|member| {
                    let (ty, name) = member.trim().split_once(' ')?;
                    Some(
                        name.split_once('[')
                            .map_or((name, ty), |(name, _)| (name, "")),
                    )
                });
                self.structs.insert(name, members.collect());
                self.takes(";");
                continue;
            }
            let (result, _) = self.until('(').split_once(' ').expect("a type and a name");
            self.types = BTreeMap::from([("run", "mo_Run"), ("return", result)]);
            self.from.clear();
            for param in self.until(')').split(',') {
                if let Some((ty, name)) = param.trim().split_once(' ') {
                    self.types.insert(name, ty);
                }
            }
            self.takes("{");
            let body = self.block();
            self.look(&body.steps);
        }
    }

    fn block(&mut self) -> Block<'t> {
        let start = Some(self.at);
        let mut steps = Vec::new();
        loop {
            self.skip();
            if self.takes("}") {
                return Block { start, steps };
            }
            self.step(&mut steps);
        }
    }

    /// Something gets a value from `text`, or nothing does, but a call in it can stop the run.
    fn set(&mut self, place: Option<&'t str>, text: &'t str, steps: &mut Vec<(Step<'t>, usize)>) {
        let stop = text.contains("(RUN").then_some("run.stop");
        for place in place.into_iter().chain(stop) {
            let reads = reads(text);
            self.from.entry(root(place)).or_default().extend(&reads);
            steps.push((Step::Set(place, reads), self.at));
        }
    }

    fn step(&mut self, steps: &mut Vec<(Step<'t>, usize)>) {
        if self.takes("if") {
            let condition = self.until('{');
            self.set(None, condition, steps);
            let mut sides = vec![self.block()];
            if self.takes("else") {
                sides.push(if self.takes("{") {
                    self.block()
                } else {
                    let mut steps = Vec::new();
                    self.step(&mut steps);
                    Block { start: None, steps }
                });
            }
            steps.push((Step::Branch(reads(condition), sides), self.at));
            return;
        }
        if self.takes("for") {
            let head = self.until('{');
            let first = head.trim_start_matches('(').split_once('=');
            if let Some((ty, name)) = first.and_then(|(new, _)| new.trim().split_once(' ')) {
                self.types.insert(name, ty);
                steps.push((Step::New(name), self.at));
                self.set(Some(name), head, steps);
            }
            let body = self.block();
            steps.push((Step::Loop(reads(head), body), self.at));
            return;
        }
        let text = self.until(';');
        if matches!(text, "break" | "continue") {
            steps.push((Step::Leave { returns: false }, self.at));
        } else if let Some(value) = text.strip_prefix("return")
            && !value.starts_with(is_word)
        {
            self.set((!value.is_empty()).then_some("return"), value, steps);
            steps.push((Step::Leave { returns: true }, self.at));
        } else {
            let (place, value) = match outside(text, '=') {
                Some(at) => (text[..at].trim(), &text[at + 1..]),
                None if text.ends_with(')') => return self.set(None, text, steps),
                None => (text, ""),
            };
            if let Some(array) = place.find('[') {
                // The position in it counts too.
                self.set(Some(&place[..array]), &text[array..], steps);
            } else if let Some((ty, name)) = place.split_once(' ') {
                self.types.insert(name, ty);
                steps.push((Step::New(name), self.at));
                self.set((!value.is_empty()).then_some(name), value, steps);
            } else {
                self.set(Some(place), value, steps);
            }
        }
    }

    /// These, and what they are computed from, also through others.
    fn wide(&self, reads: &Reads<'t>) -> Reads<'t> {
        let mut all = reads.clone();
        let mut next: Vec<_> = reads.iter().copied().collect();
        while let Some(place) = next.pop() {
            for from in self.from.get(root(place)).into_iter().flatten() {
                if all.insert(from) {
                    next.push(from);
                }
            }
        }
        all
    }

    /// Whether a place is a single number.
    fn is_one(&self, place: &str) -> bool {
        let mut parts = place.split('.');
        let first = parts.next().and_then(|name| self.types.get(name).copied());
        let ty = parts.fold(first, |ty, member| {
            self.structs.get(ty?)?.get(member).copied()
        });
        matches!(ty, Some("bool" | "int" | "uint" | "float"))
    }

    /// Whether something that changes here is computed from something else that does, or a condition looks at such a thing.
    fn mixes(&self, sides: &[&Steps<'t>]) -> bool {
        let done = Done::of(sides);
        let changes = done.changes();
        if changes.len() < 2 && changes.iter().all(|place| self.is_one(place)) {
            return false;
        }
        let meets = |reads: &Reads<'t>, own: Option<&str>| {
            self.wide(reads).iter().any(|read| {
                let mut others = changes.iter().filter(|other| Some(**other) != own);
                others.any(|other| touch(read, other))
            })
        };
        let set = done.set.iter().filter(|(place, _)| changes.contains(place));
        done.looks.iter().any(|looks| meets(looks, None))
            || set
                .into_iter()
                .any(|(place, from)| meets(from, self.is_one(place).then_some(*place)))
    }

    /// Finds the branches in danger.
    fn look(&mut self, steps: &Steps<'t>) {
        let empty = Reads::new();
        // Each branch with its sides and, if one of them leaves, with what follows as another one.
        let branches: Vec<(Reads, Vec<&Steps>, usize)> = steps
            .iter()
            .enumerate()
            .filter_map(|(i, (step, end))| {
                let (looks, mut sides): (_, Vec<&Steps>) = match step {
                    Step::Branch(looks, sides) => {
                        (looks, sides.iter().map(|side| &side.steps[..]).collect())
                    }
                    Step::Loop(_, body) if leaves(&body.steps, true) => {
                        (&empty, vec![&body.steps[..]])
                    }
                    _ => return None,
                };
                let rest = &steps[i + 1..];
                sides.push(if leaves(&steps[i..=i], false) {
                    rest
                } else {
                    &[]
                });
                Some((self.wide(looks), sides, *end))
            })
            .collect();
        for (i, (looks, sides, end)) in branches.iter().enumerate() {
            // The compiler makes one branch of two that ask the same.
            let mut others = branches.iter().enumerate().filter(|(k, _)| *k != i);
            let is_risky = self.mixes(sides)
                || others.any(|(_, (its, others, _))| {
                    !looks.is_disjoint(its) && self.mixes(&[&sides[..], &others[..]].concat())
                });
            if !is_risky {
                continue;
            }
            let rest = sides.last().expect("it was put there");
            if !Done::of(&[rest]).changes().is_empty() {
                self.found.push(*end);
            }
            let step = steps.iter().find(|(_, behind)| behind == end);
            if let Some((Step::Branch(_, sides), _)) = step {
                sides.iter().for_each(|side| self.mark(side));
            }
        }
        for (step, _) in steps {
            match step {
                Step::Branch(_, sides) => sides.iter().for_each(|side| self.look(&side.steps)),
                Step::Loop(_, body) => self.look(&body.steps),
                _ => {}
            }
        }
    }

    /// Keeps one side of a branch, if it changes anything.
    fn mark(&mut self, side: &Block<'t>) {
        if Done::of(&[&side.steps]).changes().is_empty() {
            return;
        }
        if let Some(start) = side.start {
            self.found.push(start);
            return;
        }
        for (step, _) in &side.steps {
            if let Step::Branch(_, sides) = step {
                sides.iter().for_each(|side| self.mark(side));
            }
        }
    }
}

/// Puts `mo_keep();` into those branches of functions in the dialect that NVIDIA's compiler may compute wrong. `types` has the structures that
/// they use and that aren't in `text`.
pub(crate) fn keep(text: &str, types: &str) -> String {
    let mut reader = Reader {
        text: types,
        at: 0,
        structs: Structs::new(),
        types: BTreeMap::new(),
        from: BTreeMap::new(),
        found: Vec::new(),
    };
    reader.all();
    (reader.text, reader.at) = (text, 0);
    reader.all();
    let mut found = reader.found;
    found.sort_unstable();
    found.dedup();
    let mut out = String::with_capacity(text.len() + found.len() * 12);
    let mut done = 0;
    for at in found {
        out += &text[done..at];
        // On a line of its own, if what follows is on one.
        out.push(if text[at..].starts_with('\n') {
            '\n'
        } else {
            ' '
        });
        out += "mo_keep();";
        done = at;
    }
    out + &text[done..]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A function with these statements, with `mo_keep` where it is needed.
    fn kept(steps: &str) -> String {
        let types = "struct Two { int a; int b; int at[3]; };\nstruct mo_Run { uint stop; uint rounds; };\n";
        let head = "int f(RUN, int s, int y, int z, bool d, Two t) { ";
        let text = keep(&format!("{head}{steps} }}"), types);
        let body = text.strip_prefix(head).and_then(|t| t.strip_suffix(" }"));
        body.expect("nothing else changes").to_owned()
    }

    /// Where `K` is in the text, and nowhere else.
    fn check(text: &str) {
        let expected = text.replace(" K", " mo_keep();");
        assert_eq!(kept(&text.replace(" K", "")), expected);
    }

    #[test]
    fn values_that_depend_on_each_other() {
        check("if (d) { K s = s + z; y = s + 5; }");
        check("if (d) { K y = s + 5; s = s + z; }");
        check("if (d) { K int t = s; s = y; y = t; }");
        check("int t = s * 2; if (d) { K y = t + 1; s = 7; }");
        check("if (d) { K s = y; } else { K y = s; }");
        check("if (d) { K t.a = t.b + 1; t.b = 3; }");
        check("if (d) { K t = turned(t); }");
        check("if (d) { K t.at[0] = t.at[1]; }");
        check("if (d) { K s = 1; if (s < y) { y = 2; } }");
        // The sum can stop the run, and whether it does depends on the old value.
        check("if (d) { K s = mo_add_int(RUN, s, z, 8u); }");
    }

    #[test]
    fn values_that_do_not() {
        check("if (d) { s = s + 1; y = y + z; }");
        check("if (d) { s = s + z; }");
        check("if (d) { int t = s + z; s = t * 3; } else { s = 0; }");
        check("if (d) { t.a = z; t.b = z + 1; }");
        check("if (s < 0) { mo_stop(RUN, 5u); }");
        check("if (s < y) { return s; } return y;");
        check("for (int i = 0; i < 9; i++) { s = s + y; y = y ^ s; }");
    }

    #[test]
    fn what_follows_an_early_end() {
        check("for (int i = 0; i < 9; i++) { if (d) { break; } K s = s + z; y = s + 5; }");
        check(
            "for (int i = 0; i < 9; i++) { if (d) { K s = y; continue; } K y = s; } return s + y;",
        );
        check("for (int i = 0; i < 9; i++) { if (d) { break; } s = s + z; }");
        check("for (int i = 0; i < 9; i++) { if (d) { return s; } } K s = s + z; t.a = s;");
    }

    #[test]
    fn branches_that_ask_the_same() {
        check("if (d) { K s = s + z; } if (!d) { K y = s + 5; }");
        check("bool e = z < 4; if (e) { K s = 1; } z = 3; if (z > 5) { K y = s; }");
        check("bool e = y < 4; if (e) { s = s + z; } if (d) { y = s + 5; }");
        check("if (s < 0) { K s = z; y = s; } else if (d) { K s = y; } else { K y = 1; }");
    }
}
