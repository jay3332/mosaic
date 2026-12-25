//! Keeps NVIDIA's compiler for Vulkan from mixing up old and new values in short branches.
//!
//! The one in driver 580.159.04 turns a short branch into instructions that are skipped one by one. What a variable was before the branch and
//! what it becomes there are then in one register, and the compiler still joins instructions without asking whether a register holds what
//! they need. After `if (d) { s = s + z; y = s + 5; }`, `y` can be `s + z + z + 5`. WebGPU goes through this compiler on Linux.
//!
//! A branch that writes to memory stays a branch, also if it never does and the compiler can't know that. So `mo_keep` writes something under
//! a condition that is never true, and [`keep`] calls it in the branches that are in danger. A jump takes longer than what the compiler makes
//! of a short branch, so all others stay as they are. In danger are
//!
//! - branches where something that changes is computed from something else that changes. What follows a `break`, `continue` or `return` is a
//!   side of the branch too, and after a `break` that is the next round as well.
//! - branches that change two values together, and ask the same, or one asks what the other changes. The compiler makes one of them, with
//!   everything between them.
//!
//! It puts functions into each other first, so a call counts as a branch if there is one in the function.

use std::collections::{BTreeMap, BTreeSet};

/// Variables, or parts of them, that something is computed from: `s`, `s.a`, `run.stop`. A position in an array counts as the whole array,
/// and a call of a function with a branch as a value of its own.
type Reads<'t> = BTreeSet<&'t str>;

/// A statement, as far as it matters here.
enum Step<'t> {
    /// Declares a variable.
    New(&'t str),
    /// Gives a place a value. The result of a function has the place `return`.
    Set(&'t str, Reads<'t>),
    Branch(Branch<'t>),
    Loop(Loop<'t>),
    Leave(Leave),
}

/// What `continue`, `break` and `return` leave.
#[derive(Clone, Copy, PartialEq)]
enum Leave {
    Round,
    Loop,
    Function,
}

struct Branch<'t> {
    /// What the condition looks at.
    looks: Reads<'t>,
    is_call: bool,
    sides: Vec<Side<'t>>,
    /// The position behind it.
    end: usize,
}

struct Side<'t> {
    /// Where `mo_keep` goes to keep it. A call has all places in the function.
    starts: Vec<usize>,
    steps: Vec<Step<'t>>,
}

struct Loop<'t> {
    counter: &'t str,
    /// What decides how many rounds there are.
    looks: Reads<'t>,
    body: Vec<Step<'t>>,
    /// The position behind it.
    end: usize,
}

/// What callers have to know of a function with branches.
struct Known<'t> {
    /// The type of the result.
    result: &'t str,
    /// The parameters that its conditions look at, by their number.
    asks: BTreeSet<usize>,
    /// Whether the result depends on a condition.
    is_chosen: bool,
    /// Members of `run` that it changes.
    run: Reads<'t>,
    /// Where `mo_keep` goes to keep all of its branches.
    starts: Vec<usize>,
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

/// Whether something in `a` is in `b`, or a part of it, or has a part in it.
fn meet(a: &Reads, b: &Reads) -> bool {
    let has = |a: &str, b: &str| {
        b.strip_prefix(a)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    a.iter().any(|a| b.iter().any(|b| has(a, b) || has(b, a)))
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

/// The words of an expression, and where each begins.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at + text[at..].find(is_word)?;
        let rest = &text[start..];
        let length = rest.find(|c: char| !is_word(c) && c != '.');
        at = start + length.unwrap_or(rest.len());
        Some((start, &text[start..at]))
    })
}

/// What an expression, or the head of a loop, looks at.
fn reads(text: &str) -> Reads<'_> {
    let mut all = Reads::new();
    for (start, word) in words(text) {
        let after = text[start + word.len()..].trim_start();
        // Not numbers, functions, types before a name, and what comes after a position in an array.
        let is_place = !word.starts_with(|c: char| c.is_ascii_digit())
            && !text[..start].ends_with('.')
            && !after.starts_with(|c: char| c == '(' || is_word(c));
        if is_place && !matches!(word, "RUN" | "true" | "false") {
            all.insert(word);
        }
    }
    all
}

/// What statements do, also those in branches and loops inside.
#[derive(Default)]
struct Done<'t> {
    new: BTreeSet<&'t str>,
    /// What gets a value, and what that comes from. The conditions around it count too.
    set: Vec<(&'t str, Reads<'t>)>,
    /// What the conditions look at.
    looks: Vec<Reads<'t>>,
}

impl<'t> Done<'t> {
    fn add(&mut self, steps: &[Step<'t>], around: &Reads<'t>) {
        for step in steps {
            match step {
                Step::New(name) => {
                    self.new.insert(name);
                }
                Step::Set(place, from) => self.set.push((place, from | around)),
                Step::Branch(branch) => {
                    self.looks.push(branch.looks.clone());
                    for side in &branch.sides {
                        self.add(&side.steps, &(around | &branch.looks));
                    }
                }
                Step::Loop(inner) => {
                    self.looks.push(inner.looks.clone());
                    self.add(&inner.body, &(around | &inner.looks));
                }
                Step::Leave(_) => {}
            }
        }
    }

    fn of(sides: &[&[Step<'t>]]) -> Self {
        let mut done = Self::default();
        for side in sides {
            done.add(side, &Reads::new());
        }
        done
    }

    /// What has another value afterwards. Variables of these statements themselves are gone then.
    fn changes(&self) -> Reads<'t> {
        let places = self.set.iter().map(|(place, _)| *place);
        places.filter(|p| !self.new.contains(root(p))).collect()
    }
}

/// Whether one of the statements leaves something that is around them.
fn leaves(steps: &[Step], what: Leave) -> bool {
    steps.iter().any(|step| match step {
        Step::Branch(branch) => branch.sides.iter().any(|side| leaves(&side.steps, what)),
        Step::Loop(inner) => what == Leave::Function && leaves(&inner.body, what),
        Step::Leave(leave) => *leave == what,
        Step::New(_) | Step::Set(..) => false,
    })
}

/// What is only done if nothing left at the statement `i`. `around` is the body of the loop that they are in.
fn follows<'s, 't>(steps: &'s [Step<'t>], i: usize, around: &'s [Step<'t>]) -> Vec<&'s [Step<'t>]> {
    let step = &steps[i..=i];
    if leaves(step, Leave::Function) || leaves(step, Leave::Loop) {
        vec![&steps[i + 1..], around]
    } else if leaves(step, Leave::Round) {
        vec![&steps[i + 1..]]
    } else {
        Vec::new()
    }
}

/// Where `mo_keep` goes to keep all branches in the statements.
fn starts<'t>(steps: &[Step<'t>], around: &[Step<'t>], out: &mut BTreeSet<usize>) {
    let changes = |steps: &[&[Step<'t>]]| !Done::of(steps).changes().is_empty();
    for (i, step) in steps.iter().enumerate() {
        let end = match step {
            Step::Branch(branch) => {
                for side in &branch.sides {
                    if changes(&[&side.steps]) {
                        out.extend(&side.starts);
                    }
                    starts(&side.steps, &[], out);
                }
                branch.end
            }
            Step::Loop(inner) => {
                starts(&inner.body, &inner.body, out);
                inner.end
            }
            _ => continue,
        };
        if changes(&follows(steps, i, around)) {
            out.insert(end);
        }
    }
}

/// Finds all branches in the statements, with the loops around each.
fn branches<'s, 't>(
    steps: &'s [Step<'t>],
    loops: &[&'s Loop<'t>],
    out: &mut Vec<(&'s Branch<'t>, Vec<&'s Loop<'t>>)>,
) {
    for step in steps {
        match step {
            Step::Branch(branch) => {
                out.push((branch, loops.to_vec()));
                for side in &branch.sides {
                    branches(&side.steps, loops, out);
                }
            }
            Step::Loop(inner) => branches(&inner.body, &[loops, &[inner]].concat(), out),
            _ => {}
        }
    }
}

/// Reads functions in the dialect, one after the other.
#[derive(Default)]
struct Reader<'t> {
    text: &'t str,
    at: usize,
    /// The members of structures and their types. That of an array is empty.
    structs: BTreeMap<&'t str, BTreeMap<&'t str, &'t str>>,
    /// Those with branches.
    functions: BTreeMap<&'t str, Known<'t>>,
    /// Types of the variables of this function.
    types: BTreeMap<&'t str, &'t str>,
    /// What each of them is computed from, for every time that it gets a value.
    from: BTreeMap<&'t str, Vec<Reads<'t>>>,
    /// Positions for `mo_keep();`.
    found: BTreeSet<usize>,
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

    /// Reads structures and functions up to the end.
    fn all(&mut self, text: &'t str) {
        (self.text, self.at) = (text, 0);
        loop {
            self.skip();
            if self.at == self.text.len() {
                return;
            }
            if self.takes("struct") {
                let name = self.until('{');
                let members = self.until('}').split(';').filter_map(|member| {
                    let (ty, name) = member.trim().split_once(' ')?;
                    let array = name.split_once('[');
                    Some(array.map_or((name, ty), |(name, _)| (name, "")))
                });
                self.structs.insert(name, members.collect());
                self.takes(";");
            } else {
                self.function();
            }
        }
    }

    fn function(&mut self) {
        let head = self.until('(');
        let (result, name) = head.split_once(' ').expect("a type and a name");
        self.types = BTreeMap::from([("run", "mo_Run"), ("return", result)]);
        self.from.clear();
        let mut params = Vec::new();
        for param in self.until(')').split(',') {
            let (ty, name) = param.trim().split_once(' ').unwrap_or_default();
            self.types.insert(name, ty);
            // Nobody knows where it comes from.
            self.from.insert(name, vec![Reads::new(); 2]);
            params.push(name);
        }
        self.takes("{");
        let steps = self.block();
        self.look(&steps, &[]);
        self.groups(&steps);
        let known = self.known(&steps, &params);
        if known.is_chosen || !known.run.is_empty() {
            self.functions.insert(name, known);
        }
    }

    fn known(&self, steps: &[Step<'t>], params: &[&str]) -> Known<'t> {
        let (mut all, mut asks, mut chosen) = (Vec::new(), Reads::new(), Reads::new());
        branches(steps, &[], &mut all);
        for (branch, _) in &all {
            asks.append(&mut self.wide(&branch.looks));
            // What a branch leaves out depends on it too.
            let leaves = [Leave::Round, Leave::Loop, Leave::Function]
                .into_iter()
                .any(|what| branch.sides.iter().any(|side| leaves(&side.steps, what)));
            if leaves {
                chosen.extend(self.from.keys());
            }
            for side in &branch.sides {
                chosen.append(&mut Done::of(&[&side.steps]).changes());
            }
        }
        chosen.retain(|place| !place.starts_with("run."));
        let results: &[Reads] = self.from.get("return").map_or(&[], Vec::as_slice);
        let mut run = Done::of(&[steps]).changes();
        run.retain(|place| place.starts_with("run."));
        let mut places = BTreeSet::new();
        starts(steps, &[], &mut places);
        Known {
            result: self.types["return"],
            asks: (0..params.len())
                .filter(|k| asks.iter().any(|place| root(place) == params[*k]))
                .collect(),
            is_chosen: results.len() > 1
                || results.iter().any(|from| meet(&self.wide(from), &chosen)),
            run,
            starts: places.into_iter().collect(),
        }
    }

    fn block(&mut self) -> Vec<Step<'t>> {
        let mut steps = Vec::new();
        loop {
            self.skip();
            if self.takes("}") {
                return steps;
            }
            self.step(&mut steps);
        }
    }

    /// What an expression is computed from. Calls in it that have a branch become steps of their own.
    fn expression(&mut self, text: &'t str, steps: &mut Vec<Step<'t>>) -> Reads<'t> {
        let mut all = reads(text);
        for (start, word) in words(text) {
            let args = text[start + word.len()..].strip_prefix('(');
            let (Some(known), Some(args)) = (self.functions.get(word), args) else {
                continue;
            };
            let args = &args[..outside(args, ')').expect("a call has an end")];
            let call = &text[start..start + word.len() + args.len() + 2];
            let (mut looks, mut rest) = (Reads::new(), Some(args));
            for k in 0.. {
                let Some(text) = rest else { break };
                let end = outside(text, ',').unwrap_or(text.len());
                if known.asks.contains(&k) {
                    looks.append(&mut reads(&text[..end]));
                }
                rest = text.get(end + 1..);
            }
            let mut sets: Vec<&'t str> = known.run.iter().copied().collect();
            if known.is_chosen {
                sets.push(call);
                all.insert(call);
                steps.push(Step::New(root(call)));
                self.types.insert(root(call), known.result);
            }
            let from = reads(call);
            let mut inner = Vec::new();
            for place in sets {
                let places = self.from.entry(root(place)).or_default();
                places.push(from.clone());
                inner.push(Step::Set(place, from.clone()));
            }
            let side = Side {
                starts: known.starts.clone(),
                steps: inner,
            };
            steps.push(Step::Branch(Branch {
                looks,
                is_call: true,
                sides: vec![side],
                end: self.at,
            }));
        }
        all
    }

    fn set(&mut self, place: &'t str, text: &'t str, steps: &mut Vec<Step<'t>>) {
        let from = self.expression(text, steps);
        let places = self.from.entry(root(place)).or_default();
        places.push(from.clone());
        steps.push(Step::Set(place, from));
    }

    fn side(&mut self) -> Side<'t> {
        let starts = vec![self.at];
        let steps = self.block();
        Side { starts, steps }
    }

    fn step(&mut self, steps: &mut Vec<Step<'t>>) {
        if self.takes("if") {
            let condition = self.until('{');
            let looks = self.expression(condition, steps);
            let mut sides = vec![self.side()];
            if self.takes("else") {
                if self.takes("{") {
                    sides.push(self.side());
                } else {
                    // Nothing can be put before the `if` of an `else if`, so its sides are kept.
                    let (mut steps, mut places) = (Vec::new(), BTreeSet::new());
                    self.step(&mut steps);
                    starts(&steps, &[], &mut places);
                    let starts = places.into_iter().collect();
                    sides.push(Side { starts, steps });
                }
            }
            steps.push(Step::Branch(Branch {
                looks,
                is_call: false,
                sides,
                end: self.at,
            }));
        } else if self.takes("for") {
            let head = self.until('{');
            let first = head.trim_start_matches('(').split_once('=');
            let counter = first.and_then(|(new, _)| new.trim().split_once(' '));
            let (ty, counter) = counter.expect("a loop has a counter");
            self.types.insert(counter, ty);
            steps.push(Step::New(counter));
            // It gets a new value in every round.
            self.set(counter, head, steps);
            self.set(counter, head, steps);
            let mut body = self.block();
            let is_used = |(place, sets): (&&str, &Vec<Reads>)| {
                *place != counter && sets.iter().any(|from| from.contains(counter))
            };
            if self.from.iter().any(is_used) {
                body.insert(0, Step::Set(counter, Reads::from([counter])));
            }
            steps.push(Step::Loop(Loop {
                counter,
                looks: reads(head),
                body,
                end: self.at,
            }));
        } else {
            let text = self.until(';');
            self.simple(text, steps);
        }
    }

    fn simple(&mut self, text: &'t str, steps: &mut Vec<Step<'t>>) {
        let result = text.strip_prefix("return");
        if let Some(value) = result.filter(|value| !value.starts_with(is_word)) {
            if !value.is_empty() {
                self.set("return", value, steps);
            }
            steps.push(Step::Leave(Leave::Function));
        } else if text == "break" {
            steps.push(Step::Leave(Leave::Loop));
        } else if text == "continue" {
            steps.push(Step::Leave(Leave::Round));
        } else if let Some(at) = outside(text, '=') {
            let (place, value) = (text[..at].trim(), &text[at + 1..]);
            if let Some(array) = place.find('[') {
                // The position in it counts too.
                self.set(&place[..array], &text[array..], steps);
            } else if let Some((ty, name)) = place.split_once(' ') {
                self.types.insert(name, ty);
                steps.push(Step::New(name));
                self.set(name, value, steps);
            } else {
                self.set(place, value, steps);
            }
        } else if text.ends_with(')') {
            self.expression(text, steps);
        } else if let Some((ty, name)) = text.split_once(' ') {
            self.types.insert(name, ty);
            steps.push(Step::New(name));
        }
    }

    /// Follows what is computed from what, as far as `is_followed` says. Gives everything on the way, and where it ends.
    fn through(
        &self,
        reads: &Reads<'t>,
        is_followed: impl Fn(&[Reads<'t>]) -> bool,
    ) -> [Reads<'t>; 2] {
        let (mut all, mut ends) = (reads.clone(), Reads::new());
        let mut next: Vec<&'t str> = reads.iter().copied().collect();
        while let Some(place) = next.pop() {
            match self.from.get(root(place)) {
                Some(sets) if is_followed(sets) => {
                    for from in sets.iter().flatten() {
                        if all.insert(from) {
                            next.push(from);
                        }
                    }
                }
                _ => {
                    ends.insert(root(place));
                }
            }
        }
        [all, ends]
    }

    /// These, and everything that they are computed from.
    fn wide(&self, reads: &Reads<'t>) -> Reads<'t> {
        let [all, _] = self.through(reads, |_| true);
        all
    }

    /// What a condition depends on in the end: what gets a value more than once, or comes from outside.
    fn asked(&self, reads: &Reads<'t>) -> Reads<'t> {
        let [_, ends] = self.through(reads, |sets| sets.len() == 1);
        ends
    }

    /// Whether a place is a single number.
    fn is_one(&self, place: &str) -> bool {
        let mut parts = place.split('.');
        let mut ty = parts.next().and_then(|name| self.types.get(name).copied());
        // What follows a point in a call is no member.
        for member in parts.filter(|_| !place.contains('(')) {
            ty = ty.and_then(|ty| self.structs.get(ty)?.get(member).copied());
        }
        matches!(ty, Some("bool" | "int" | "uint" | "float"))
    }

    /// Whether something that changes here is computed from something else that does, or a condition looks at such a thing.
    fn mixes(&self, sides: &[&[Step<'t>]]) -> bool {
        let done = Done::of(sides);
        let changes = done.changes();
        if changes.len() < 2 && changes.iter().all(|place| self.is_one(place)) {
            return false;
        }
        let is_mixed = |(place, from): &(&'t str, Reads<'t>)| {
            let mut others = changes.clone();
            if self.is_one(place) {
                others.remove(place);
            }
            changes.contains(place) && meet(&self.wide(from), &others)
        };
        let mut looks = done.looks.iter();
        looks.any(|looks| meet(&self.wide(looks), &changes)) || done.set.iter().any(is_mixed)
    }

    /// Finds branches where a value depends on another one.
    fn look(&mut self, steps: &[Step<'t>], around: &[Step<'t>]) {
        for (i, step) in steps.iter().enumerate() {
            let rest = follows(steps, i, around);
            let (mut sides, end): (Vec<&[Step]>, _) = match step {
                Step::Branch(branch) => {
                    let sides = branch.sides.iter();
                    (sides.map(|side| &side.steps[..]).collect(), branch.end)
                }
                Step::Loop(inner) if !rest.is_empty() => (vec![&inner.body[..]], inner.end),
                _ => (Vec::new(), 0),
            };
            sides.extend(&rest);
            if self.mixes(&sides) {
                if let Step::Branch(branch) = step {
                    self.mark(branch);
                }
                if !Done::of(&rest).changes().is_empty() {
                    self.found.insert(end);
                }
            }
            match step {
                Step::Branch(branch) => {
                    for side in &branch.sides {
                        self.look(&side.steps, &[]);
                    }
                }
                Step::Loop(inner) => self.look(&inner.body, &inner.body),
                _ => {}
            }
        }
    }

    /// Finds branches that belong together and change two values.
    fn groups(&mut self, steps: &[Step<'t>]) {
        let (mut all, mut asking) = (Vec::new(), Vec::new());
        branches(steps, &[], &mut all);
        for (branch, loops) in all {
            let sides: Vec<_> = branch.sides.iter().map(|side| &side.steps[..]).collect();
            let mut changes = Done::of(&sides).changes();
            changes.retain(|place| !place.starts_with("run."));
            let asked = self.asked(&branch.looks);
            if asked.is_empty() || changes.is_empty() {
                continue;
            }
            // If the loop doesn't change what it asks, or only the branch does, the compiler can know what the next round asks.
            let is_again = loops.iter().any(|round| {
                let mut others = Done::of(&[&round.body]).changes();
                others.insert(round.counter);
                !meet(&others, &asked) && !meet(&others, &branch.looks) || meet(&changes, &asked)
            });
            asking.push((branch, asked, changes, is_again));
        }
        let mut groups: Vec<usize> = (0..asking.len()).collect();
        for (i, (branch, asked, changes, _)) in asking.iter().enumerate() {
            for (k, (other, its, others, _)) in asking[..i].iter().enumerate() {
                let is_close = (branch.is_call || other.is_call) && meet(asked, its);
                if asked == its || is_close || meet(changes, its) || meet(others, asked) {
                    let (old, new) = (groups[i], groups[k]);
                    groups
                        .iter_mut()
                        .filter(|g| **g == old)
                        .for_each(|g| *g = new);
                }
            }
        }
        for (i, (branch, _, _, is_again)) in asking.iter().enumerate() {
            let group = || (0..asking.len()).filter(|&k| groups[k] == groups[i]);
            let together: Reads = group().flat_map(|k| &asking[k].2).copied().collect();
            if together.len() > 1 && (*is_again || group().count() > 1) {
                self.mark(branch);
            }
        }
    }

    /// Keeps the sides of a branch that change something.
    fn mark(&mut self, branch: &Branch<'t>) {
        for side in &branch.sides {
            if !Done::of(&[&side.steps]).changes().is_empty() {
                self.found.extend(&side.starts);
            }
        }
    }
}

/// Puts `mo_keep();` into those branches of functions in the dialect that NVIDIA's compiler may compute wrong. Each function comes after those
/// that it calls. `types` has the structures that they use and that aren't in `text`.
pub(crate) fn keep(text: &str, types: &str) -> String {
    let mut reader = Reader::default();
    reader.all(types);
    reader.all(text);
    let mut out = String::with_capacity(text.len() + reader.found.len() * 12);
    let mut done = 0;
    for at in reader.found {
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

    const TYPES: &str = "struct Two { int a; int b; int at[3]; };
struct mo_Run { uint stop; uint rounds; };
";
    const LIBRARY: &str =
        "void mo_stop(RUN, uint code) { if (run.stop == 0u) { run.stop = code; } }
int mo_add_int(RUN, int a, int b, uint site) {
  int r = int(uint(a) + uint(b));
  if (((a ^ r) & (b ^ r)) < 0) { mo_stop(RUN, site + 1u); }
  return r;
}
";

    /// `mo_keep` goes where `K` is in the text, and nowhere else.
    fn check_all(text: &str) {
        let expected = text.replace(" K", " mo_keep();");
        assert_eq!(keep(&text.replace(" K", ""), TYPES), expected);
    }

    /// The same for the statements of a function.
    fn check(steps: &str) {
        check_all(&format!(
            "{LIBRARY}int f(RUN, int s, int y, int z, bool d, Two t) {{ {steps} }}"
        ));
    }

    #[test]
    fn values_that_depend_on_each_other() {
        check("if (d) { K s = s + z; y = s + 5; }");
        check("if d { K y = s + 5; s = s + z; }");
        check("if (d) { K int t = s; s = y; y = t; }");
        check("int t = s * 2; if (d) { K y = t + 1; s = 7; }");
        check("if (d) { K s = y; } else { K y = s; }");
        check("if (d) { K t.a = t.b + 1; t.b = 3; }");
        check("if (d) { K t = turned(t); }");
        check("if (d) { K t.at[s + 1] = t.at[1]; }");
        // The inner one asks what the outer one changes.
        check("if (d) { K s = 1; if (s < y) { K y = 2; } }");
        check("if (d) { K s = z; y = s; } else if (z < 3) { K s = y; } else { K y = 1; }");
        // The sum can stop the run, and whether it does depends on the old value.
        check("if (d) { K s = mo_add_int(RUN, s, z, 8u); }");
    }

    #[test]
    fn values_that_do_not() {
        check("if (d) { s = s + 1; y = y + z; }");
        check("// With a comment.\n if (d) { s = s + z; }");
        check("if (d) { int t = s + z; s = t * 3; } else { s = 0; }");
        check("if (d) { t.a = z; t.b = z + 1; }");
        check("if (s < 0) { mo_stop(RUN, 5u); }");
        check("if (s < y) { return s; } return y;");
        check("for (int i = 0; i < 9; i++) { s = s + y; y = y ^ s; }");
        check("s = mo_add_int(RUN, s, z, 8u); y = mo_add_int(RUN, s, z, 9u);");
    }

    #[test]
    fn what_follows_an_early_end() {
        check("for (int i = 0; i < 9; i++) { if (d) { break; } K s = s + z; y = s + 5; }");
        check("for (int i = 0; i < 9; i++) { if (i == z) { K s = y; continue; } K y = s; }");
        check("for (int i = 0; i < 9; i++) { if (d) { break; } s = s + z; }");
        check("for (int i = 0; i < 9; i++) { if (d) { return 1; } } K s = s + z; t.a = s;");
        // The next round changes `s`.
        check(
            "for (int i = 0; i < 4; i++) { s = s + 5; if (i == z) { K y = s; break; } K t.a = s; }",
        );
        check(
            "for (int i = 0; i < 4; i++) { s = s + 5; if (i == z) { y = s; continue; } t.a = s; }",
        );
    }

    #[test]
    fn branches_that_ask_the_same() {
        check("if (d) { K s = s + z; } if (!d) { K y = z + 5; }");
        check("bool e = z < 4; if (e) { K s = 1; } if (z > 5) { K y = z; }");
        check("bool e = z < 4; if (e) { s = 1; } if (d) { y = z; }");
        check("bool e = false; if (d) { K s = s + z; e = true; } if (e) { K y = s; }");
        check("if (s < 0) { s = 0; } if (s > 9) { s = 9; }");
        check("for (int i = 0; i < 4; i++) { if (d) { K s = 1; t.a = 2; } }");
        check("for (int i = 0; i < 4; i++) { if (i == 2) { s = 1; t.a = 2; } }");
    }

    #[test]
    fn functions_with_branches() {
        let up = "int up(bool d, int a) { if (d) { K return a + 1; } K return a; }";
        check_all(&format!(
            "{up}\nint f(bool d, int s, int y) {{ s = up(d, s); y = up(d, y); return s * y; }}"
        ));
        let turned = "Two turned(bool d, Two t) { if (d) { K t.a = t.b; t.b = 1; } return t; }";
        check_all(&format!(
            "{turned}\nTwo f(bool d, Two t) {{ t = turned(d, t); return t; }}"
        ));
        let up = up.replace(" K", "");
        check_all(&format!(
            "{up}\nint f(bool d, bool e, int s, int y) {{ s = up(d, s); y = up(e, y); return s * y; }}"
        ));
    }
}
