//! Which part of a variable something changes. A field that gets a value changes nothing about the other fields.

use std::collections::HashSet;

use mosaic_base::Symbol;

use super::term::{HIDDEN, Node, Term, Terms};

/// A variable, or a field of it, or a field of that.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    pub(super) variable: u32,
    /// The operations that lead to it: `.size`, or `.0` in a tuple.
    fields: Vec<Symbol>,
    /// Whether it ends in an item, so that no field can follow.
    is_cut: bool,
}

impl Part {
    /// A field of it, as [`Terms::unknown`] writes it: with a dot in front. What is behind an item changes the whole list.
    pub fn field(&mut self, operation: Symbol) {
        if !self.is_cut {
            self.fields.push(operation);
        }
    }
}

/// Whether an operation reads a field. A function that is called on a value is written with a dot too, but may read all fields.
fn is_field(operation: Symbol) -> bool {
    let name = operation.as_str();
    name.starts_with('.') && !name.contains(HIDDEN)
}

impl Terms {
    /// What a new value for a path changes: `x.rows` for `x.rows[2].size`.
    pub fn part(&self, place: Term) -> Option<Part> {
        let (mut place, mut fields, mut is_cut) = (place, Vec::new(), false);
        loop {
            match self.node(place) {
                Node::Name(variable) => {
                    fields.reverse();
                    return Some(Part {
                        variable: *variable,
                        fields,
                        is_cut,
                    });
                }
                Node::Unknown(operation, operands) => {
                    if is_field(*operation) && operands.len() == 1 {
                        fields.push(*operation);
                    } else {
                        fields.clear();
                        is_cut = true;
                    }
                    place = *operands.first()?;
                }
                _ => return None,
            }
        }
    }

    /// The variable and the fields of a term that is nothing but a path of them.
    fn path(&self, term: Term) -> Option<Part> {
        self.part(term).filter(|part| !part.is_cut)
    }

    /// Whether the value of a term can change with a part of a variable.
    pub(super) fn touches(&self, term: Term, part: &Part) -> bool {
        if self.mask(term) & Self::bit(part.variable) == 0 {
            return false;
        }
        let (mut seen, mut open) = (HashSet::new(), vec![term]);
        while let Some(term) = open.pop() {
            if !seen.insert(term) {
                continue;
            }
            let Some(path) = self.path(term) else {
                open.extend(self.operands(term));
                continue;
            };
            let mut steps = path.fields.iter().zip(&part.fields);
            if path.variable == part.variable && steps.all(|(a, b)| a == b) {
                return true;
            }
        }
        false
    }

    /// The place in a term that a part of a variable is: `x.size` in `x.size > x.rows.count`.
    pub(super) fn find_part(&self, term: Term, part: &Part) -> Option<Term> {
        let is_it = |term: &Term| self.path(*term).as_ref() == Some(part);
        self.within([term]).into_iter().find(is_it)
    }
}
