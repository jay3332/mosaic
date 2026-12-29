//! Looking into expressions: their parts, the names in them, and how they are written in messages.

use std::collections::HashSet;

use mosaic_base::Symbol;

use super::constant::Number;
use super::facts::Known;
use super::part::Part;
use super::term::{
    Arith, Compare, HIDDEN, ITEMS, Info, Kind, Node, RANGE, RANGE_WITH_END, Refinement, Stability,
    Term, Terms, operands,
};

impl Terms {
    pub(super) fn info(&self, term: Term) -> &Info {
        &self.infos[term.0 as usize]
    }

    pub(super) fn node(&self, term: Term) -> &Node {
        &self.info(term).node
    }

    /// What the values of an expression are.
    pub fn kind(&self, term: Term) -> Kind {
        self.info(term).kind
    }

    /// The refinement type that a name or unknown value was declared with.
    pub fn refinement_of(&self, term: Term) -> Option<Refinement> {
        self.info(term).refinement
    }

    pub(super) fn number(&self, term: Term) -> Option<Number> {
        match self.node(term) {
            Node::Whole(value) => Some(Number::Whole(*value)),
            Node::Float(bits) => Some(Number::Float(f64::from_bits(*bits))),
            _ => None,
        }
    }

    pub(super) fn stability(&self, name: u32) -> Stability {
        self.names[name as usize].stability
    }

    /// Whether an operation or comparison of numbers has its meaning in linear arithmetic. Others are unknown values.
    pub(super) fn is_linear(&self, term: Term) -> bool {
        let is_constant = |term: &Term| self.number(*term).is_some();
        match self.node(term) {
            Node::Arith(op, [a, b]) if self.kind(term).is_whole() => match op {
                Arith::Add | Arith::Sub => true,
                Arith::Mul => is_constant(a) || is_constant(b),
                Arith::Div | Arith::Rem => is_constant(b) && *self.node(*b) != Node::Whole(0),
            },
            Node::Neg(_) => self.kind(term).is_whole(),
            // Of floats and dimensions only comparisons with constants count.
            Node::Compare(_, [a, b]) => match self.kind(*a) {
                Kind::Float | Kind::Float32 | Kind::Bytes => is_constant(a) || is_constant(b),
                _ => true,
            },
            _ => false,
        }
    }

    /// The name that a path starts with: `x` for `x`, `x.size` and `x.rows[2]`.
    pub(super) fn variable(&self, place: Term) -> Option<u32> {
        let mut place = place;
        loop {
            match self.node(place) {
                Node::Name(name) => return Some(*name),
                Node::Unknown(_, operands) => place = *operands.first()?,
                _ => return None,
            }
        }
    }

    /// The bit of a name in [`Self::mask`].
    pub(super) fn bit(name: u32) -> u64 {
        1 << (name % 64)
    }

    /// A bit for each name that occurs in a term. Different names can share one.
    pub(super) fn mask(&self, term: Term) -> u64 {
        self.masks[term.0 as usize]
    }

    /// Whether a name for which `wanted` holds occurs in a term.
    pub(super) fn mentions(&self, term: Term, wanted: impl Fn(u32) -> bool) -> bool {
        // Most facts are about one name or two.
        if let Node::Name(name) = self.node(term) {
            return wanted(*name);
        }
        let parts = self.within([term]);
        parts
            .iter()
            .any(|part| matches!(self.node(*part), Node::Name(name) if wanted(*name)))
    }

    /// Whether a term is about one of these parts of variables, or about a state if `states`. What is derived from states counts for each of
    /// them.
    pub fn is_about(&self, term: Term, parts: &[Part], states: bool) -> bool {
        let changed: Vec<Symbol> = parts
            .iter()
            .map(|part| &self.names[part.variable as usize])
            .filter(|name| name.stability == Stability::State)
            .map(|name| name.text)
            .collect();
        let states_change = states || !changed.is_empty();
        parts.iter().any(|part| self.touches(term, part))
            || states_change
                && self.mentions(term, |name| match self.stability(name) {
                    Stability::State | Stability::Given => states,
                    Stability::Derived => {
                        let reads = self.names[name as usize].reads.as_ref();
                        states
                            || reads.is_none_or(|reads| changed.iter().any(|it| reads.contains(it)))
                    }
                    Stability::Fixed | Stability::Variable => false,
                })
    }

    /// The name or the field in a term that makes it one that [`Self::is_about`] finds.
    pub(super) fn changed_in(&self, term: Term, parts: &[Part], states: bool) -> Option<Term> {
        if !self.is_about(term, parts, states) {
            return None;
        }
        let mut changed = parts.iter();
        let itself = changed.find_map(|part| self.find_part(term, part));
        itself.or_else(|| {
            let mut names = self.within([term]).into_iter();
            names.find(|name| {
                matches!(self.node(*name), Node::Name(_)) && self.is_about(*name, parts, states)
            })
        })
    }

    /// The operands of a term.
    pub(super) fn operands(&self, term: Term) -> &[Term] {
        operands(self.node(term))
    }

    /// Every term in some terms, each once, operands before what uses them.
    pub(super) fn within(&self, roots: impl IntoIterator<Item = Term>) -> Vec<Term> {
        let mut seen: HashSet<Term> = HashSet::new();
        let mut open: Vec<Term> = roots.into_iter().collect();
        let mut found = Vec::new();
        while let Some(term) = open.pop() {
            if seen.insert(term) {
                found.push(term);
                open.extend(self.operands(term));
            }
        }
        // A term is made after its operands.
        found.sort_unstable();
        found
    }

    /// A term as it could be written in a program, for messages. Long ones are cut.
    pub fn show(&self, term: Term) -> String {
        let mut text = String::new();
        self.write(&mut text, term, 0, 6);
        text
    }

    /// For a message about what can change: `` `left` ``, or `a state` for all of them.
    pub fn show_changed(&self, term: Term) -> String {
        match self.show(term).as_str() {
            // All states together have no name.
            "…" => "a state".to_owned(),
            name => format!("`{name}`"),
        }
    }

    /// A name in a fact that can get another value, for a message. One that `value` has too comes first.
    pub(super) fn changeable(&self, known: Known, value: Term) -> String {
        let (first, second) = match known {
            Known::True(condition) => (condition, condition),
            Known::Same(place, value) => (place, value),
        };
        let mut found: Option<u32> = None;
        let mut best: Option<u32> = None;
        for term in [first, second] {
            for part in self.within([term]) {
                if let Node::Name(name) = *self.node(part)
                    && self.stability(name) != Stability::Fixed
                {
                    found = found.or(Some(name));
                    if self.mentions(value, |other| other == name) {
                        best = best.or(Some(name));
                    }
                }
            }
        }
        match best.or(found) {
            Some(name) => format!("`{}`", self.names[name as usize].text),
            None => "a state".to_owned(),
        }
    }

    /// `strength` is that of the operator around it, and `depth` how many levels are still written.
    fn write(&self, out: &mut String, term: Term, strength: u8, depth: u8) {
        if depth == 0 {
            out.push('…');
            return;
        }
        let list = |out: &mut String, terms: &[Term]| {
            // That a call reads states isn't written there either.
            let terms = terms.iter().filter(|term| Some(**term) != self.states);
            for (i, term) in terms.enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                self.write(out, *term, 0, depth - 1);
            }
        };
        let binary = |out: &mut String, sign: &str, own: u8, [a, b]: &[Term; 2]| {
            if own < strength {
                out.push('(');
            }
            self.write(out, *a, own, depth - 1);
            out.push(' ');
            out.push_str(sign);
            out.push(' ');
            self.write(out, *b, own + 1, depth - 1);
            if own < strength {
                out.push(')');
            }
        };
        match self.node(term) {
            Node::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Node::Whole(value) => match (self.kind(term), u32::try_from(*value)) {
                (Kind::Char, Ok(code)) => match char::from_u32(code) {
                    Some(c) => out.push_str(&format!("{c:?}")),
                    None => out.push_str(&value.to_string()),
                },
                _ => out.push_str(&value.to_string()),
            },
            Node::Float(bits) => out.push_str(&f64::from_bits(*bits).to_string()),
            Node::Name(name) => {
                let text = self.names[*name as usize].text;
                out.push_str(if text.is_empty() {
                    "…"
                } else {
                    text.as_str()
                });
            }
            Node::Count(of) => {
                self.write(out, *of, 9, depth - 1);
                out.push_str(".count");
            }
            Node::Convert(of) => self.write(out, *of, strength, depth),
            Node::Neg(a) => {
                out.push('-');
                self.write(out, *a, 8, depth - 1);
            }
            Node::Abs(a) => {
                self.write(out, *a, 9, depth - 1);
                out.push_str(".abs()");
            }
            Node::Not(a) => {
                if let Node::Compare(Compare::Eq, sides) = self.node(*a) {
                    binary(out, "!=", 4, sides);
                } else {
                    out.push('!');
                    self.write(out, *a, 8, depth - 1);
                }
            }
            Node::Arith(op, sides) => match op {
                Arith::Add => binary(out, "+", 6, sides),
                Arith::Sub => binary(out, "-", 6, sides),
                Arith::Mul => binary(out, "*", 7, sides),
                Arith::Div => binary(out, "/", 7, sides),
                Arith::Rem => binary(out, "%", 7, sides),
            },
            Node::Min(sides) => {
                out.push_str("min(");
                list(out, sides);
                out.push(')');
            }
            Node::Max(sides) => {
                out.push_str("max(");
                list(out, sides);
                out.push(')');
            }
            Node::Compare(how, sides) => binary(out, how.text(), 4, sides),
            Node::And(sides) => binary(out, "&&", 3, sides),
            Node::Or(sides) => binary(out, "||", 2, sides),
            Node::If([condition, then, other]) => {
                out.push_str("if ");
                self.write(out, *condition, 0, depth - 1);
                out.push_str(" { ");
                self.write(out, *then, 0, depth - 1);
                out.push_str(" } else { ");
                self.write(out, *other, 0, depth - 1);
                out.push_str(" }");
            }
            Node::Unknown(operation, operands) => match (written(operation), &**operands) {
                ("[]", [of, index]) => {
                    self.write(out, *of, 9, depth - 1);
                    out.push('[');
                    self.write(out, *index, 0, depth - 1);
                    out.push(']');
                }
                (ITEMS, items) => {
                    out.push('[');
                    list(out, items);
                    out.push(']');
                }
                (RANGE | RANGE_WITH_END, [from, to]) => {
                    let sign = if operation.as_str() == RANGE {
                        "..<"
                    } else {
                        ".."
                    };
                    out.push('(');
                    self.write(out, *from, 6, depth - 1);
                    out.push_str(sign);
                    self.write(out, *to, 6, depth - 1);
                    out.push(')');
                }
                ("List.part", [of, from, to]) => {
                    self.write(out, *of, 9, depth - 1);
                    out.push('[');
                    self.write(out, *from, 6, depth - 1);
                    out.push_str("..<");
                    self.write(out, *to, 6, depth - 1);
                    out.push(']');
                }
                // A function of the program can have the same name.
                ("call", [function, arguments @ ..]) if operation.as_str() == "call" => {
                    self.write(out, *function, 9, depth - 1);
                    out.push('(');
                    list(out, arguments);
                    out.push(')');
                }
                // The value of an optional that has one: what is compared is written without it.
                (".some", [of]) => self.write(out, *of, strength, depth),
                // A text that is written there.
                (text, []) if text.starts_with('"') => out.push_str(text),
                (member, [of, arguments @ ..])
                    if member.starts_with('.')
                        || member.starts_with("List.") && member != "List.filled" =>
                {
                    self.write(out, *of, 9, depth - 1);
                    out.push_str(member.trim_start_matches("List"));
                    if arguments.iter().any(|a| Some(*a) != self.states) {
                        out.push('(');
                        list(out, arguments);
                        out.push(')');
                    }
                }
                // The item that a `forall` is about, whatever its name is.
                ("", []) => out.push_str("it"),
                (word @ ("forall" | "exists"), [domain, conditions @ ..])
                    if operation.as_str().contains(HIDDEN) =>
                {
                    out.push_str(word);
                    out.push_str(" it in ");
                    self.write(out, *domain, 0, depth - 1);
                    if let [filter, _] = conditions {
                        out.push_str(" where ");
                        self.write(out, *filter, 0, depth - 1);
                    }
                    out.push_str(" { ");
                    if let Some(body) = conditions.last() {
                        self.write(out, *body, 0, depth - 1);
                    }
                    out.push_str(" }");
                }
                (sign, [a, b]) if !sign.starts_with(char::is_alphabetic) => {
                    binary(out, sign, 4, &[*a, *b]);
                }
                (function, arguments) => {
                    out.push_str(function);
                    out.push('(');
                    list(out, arguments);
                    out.push(')');
                }
            },
        }
    }
}

/// How an operation is written in messages.
fn written(operation: &Symbol) -> &str {
    let name = operation.as_str();
    name.split_once(HIDDEN).map_or(name, |(shown, _)| shown)
}
