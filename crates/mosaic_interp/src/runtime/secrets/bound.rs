//! Which states a program shows in fields for passwords, by its text: `value: bind password` with `input: .password`. So such a state is known
//! also while its field isn't on the screen.
//!
//! This follows a value as long as it is only handed on, through properties, computed values, parts of a struct and services. What code does with
//! it is up to [`Secrets`](super::Secrets).

use std::collections::{HashMap, HashSet};

use mosaic_abi::{InputKind, NodeKind, PropId};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    BlockId, CellId, CellKind, CompId, CompUse, Const, Expr, ExprKind, Node, Program, ServiceId,
};
use mosaic_scene::Str;

use crate::Value;

/// The way to a part of a value, by the numbers of fields.
type Path = Vec<u32>;

/// When what is in a cell is a password.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum When {
    Always,
    /// When this property of its component says so: it is `true`, or the kind of a field for passwords.
    If(CellId),
}

/// What an expression says about a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    Yes,
    No,
    /// What this property says.
    Like(CellId),
    Unknown,
}

/// See the [module](self).
#[derive(Debug, Default)]
pub(super) struct Bound {
    found: HashMap<CompId, Vec<(CellId, Path)>>,
}

impl Bound {
    pub fn of(program: &Program) -> Self {
        let mut views = HashMap::new();
        for (id, comp) in program.comps.iter_enumerated() {
            let mut all = Views::default();
            read::walk_component(&mut all, comp);
            views.insert(id, all);
        }
        let mut finder = Finder {
            program,
            known: HashSet::new(),
            open: Vec::new(),
        };
        for (comp, all) in &views {
            for field in &all.fields {
                finder.field(*comp, field);
            }
        }
        // Who uses which component.
        let mut uses: HashMap<CompId, Vec<(CompId, &CompUse)>> = HashMap::new();
        for (comp, all) in &views {
            for usage in &all.uses {
                uses.entry(usage.comp).or_default().push((*comp, usage));
            }
        }
        while let Some((comp, cell, path, when)) = finder.open.pop() {
            for (user, usage) in uses.get(&comp).into_iter().flatten() {
                finder.usage(*user, usage, cell, &path, when);
            }
        }
        let mut bound = Self::default();
        for (comp, cell, path, when) in finder.known {
            if when == When::Always {
                bound.found.entry(comp).or_default().push((cell, path));
            }
        }
        bound
    }

    pub fn is_empty(&self) -> bool {
        self.found.is_empty()
    }

    /// The cells of a component that have passwords.
    pub fn cells(&self, comp: CompId) -> impl Iterator<Item = CellId> + '_ {
        let found = self.found.get(&comp).into_iter().flatten();
        found.map(|(cell, _)| *cell)
    }

    /// The passwords in the value of a cell.
    pub fn texts(&self, comp: CompId, cell: CellId, value: &Value, texts: &mut Vec<Str>) {
        let found = self.found.get(&comp).into_iter().flatten();
        for (_, path) in found.filter(|(other, _)| *other == cell) {
            texts_at(value, path, texts);
        }
    }
}

fn texts_at(value: &Value, path: &[u32], texts: &mut Vec<Str>) {
    match (value, path) {
        (Value::Some(value), _) => texts_at(value, path, texts),
        (Value::Struct(parts), [first, rest @ ..]) => {
            if let Some(part) = parts.as_slice().get(*first as usize) {
                texts_at(part, rest, texts);
            }
        }
        (Value::Str(text), []) if !text.as_str().is_empty() => texts.push(text.clone()),
        _ => {}
    }
}

/// What a component shows.
#[derive(Default)]
struct Views {
    fields: Vec<Node>,
    uses: Vec<CompUse>,
}

impl Visitor for Views {
    fn node(&mut self, block: BlockId, node: &Node) {
        if node.kind == NodeKind::TextInput {
            self.fields.push(Node {
                children: Vec::new(),
                ..node.clone()
            });
        }
        read::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        self.uses.push(usage.clone());
        read::walk_comp_use(self, usage);
    }
}

struct Finder<'a> {
    program: &'a Program,
    known: HashSet<(CompId, CellId, Path, When)>,
    /// Properties, whose users have to be looked at.
    open: Vec<(CompId, CellId, Path, When)>,
}

impl Finder<'_> {
    fn field(&mut self, comp: CompId, field: &Node) {
        let rules = field.rules.iter().flat_map(|rule| &rule.attrs);
        let attrs: Vec<_> = field.attrs.iter().chain(rules).collect();
        let says = |prop: PropId| {
            let of_prop = attrs.iter().filter(move |attr| attr.prop == prop);
            of_prop.map(|attr| says(&attr.value.expr))
        };
        let mut whens: Vec<When> = Vec::new();
        for one in says(PropId::Input).chain(says(PropId::Secure)) {
            match one {
                Says::Yes => whens.push(When::Always),
                Says::Like(cell) => whens.push(When::If(cell)),
                Says::No | Says::Unknown => {}
            }
        }
        // Something decides it while the program runs, such as a button that shows what is typed.
        if whens.is_empty()
            && says(PropId::Input)
                .chain(says(PropId::Secure))
                .any(|one| one == Says::Unknown)
        {
            whens.push(When::Always);
        }
        let values = attrs.iter().filter(|attr| attr.prop == PropId::Value);
        for value in values {
            for when in &whens {
                self.moves(comp, &value.value.expr, &[], *when);
            }
        }
    }

    /// A component is used, and what is given for this property is a password.
    fn usage(&mut self, user: CompId, usage: &CompUse, cell: CellId, path: &[u32], when: When) {
        let given = |cell: CellId| {
            let given = usage.props.iter().find(|(prop, _)| *prop == cell);
            given.map(|(_, code)| &code.expr)
        };
        let when = match when {
            When::Always => When::Always,
            When::If(prop) => {
                let is_there = given(prop).map(|expr| (says(expr), true));
                let usual = || {
                    let props = &self.program.comps[usage.comp].props;
                    let default = props
                        .iter()
                        .find(|one| one.cell == prop)?
                        .default
                        .as_ref()?;
                    Some((says(&default.expr), false))
                };
                match is_there.or_else(usual) {
                    Some((Says::Yes | Says::Unknown, _)) => When::Always,
                    Some((Says::Like(cell), true)) => When::If(cell),
                    Some((Says::Like(_), false)) => When::Always,
                    Some((Says::No, _)) | None => return,
                }
            }
        };
        if let Some(expr) = given(cell) {
            self.moves(user, expr, path, when);
        }
    }

    /// What an expression gives is a password, at this part of it. Finds the cells that it is from.
    fn moves(&mut self, comp: CompId, expr: &Expr, path: &[u32], when: When) {
        match &expr.kind {
            ExprKind::Cell(cell) => self.cell(comp, *cell, path.to_vec(), when),
            ExprKind::ServiceCell(service, index) => self.service(*service, *index, path),
            ExprKind::Field(inner, field) => {
                let path: Path = std::iter::once(*field)
                    .chain(path.iter().copied())
                    .collect();
                self.moves(comp, inner, &path, when);
            }
            ExprKind::Convert(_, inner)
            | ExprKind::Some(inner)
            | ExprKind::Block(_, Some(inner)) => self.moves(comp, inner, path, when),
            ExprKind::If(_, then, or_else) => {
                self.moves(comp, then, path, when);
                if let Some(or_else) = or_else {
                    self.moves(comp, or_else, path, when);
                }
            }
            ExprKind::Match(_, arms) => {
                for arm in arms {
                    self.moves(comp, &arm.body, path, when);
                }
            }
            _ => {}
        }
    }

    fn cell(&mut self, comp: CompId, cell: CellId, path: Path, when: When) {
        let kind = &self.program.comps[comp].cells[cell].kind;
        let is_property = matches!(kind, CellKind::Prop);
        // Only who uses the component can say what its properties are.
        let when = if is_property { when } else { When::Always };
        let new = (comp, cell, path, when);
        if !self.known.insert(new.clone()) {
            return;
        }
        let (.., path, _) = &new;
        match kind {
            CellKind::Prop => self.open.push(new),
            CellKind::Computed(code) | CellKind::Let(code) => {
                self.moves(comp, &code.expr, path, when);
            }
            CellKind::Service(service, index) => self.service(*service, *index, path),
            _ => {}
        }
    }

    fn service(&mut self, service: ServiceId, index: u32, path: &[u32]) {
        for (comp, one) in self.program.comps.iter_enumerated() {
            let implements = one.implements.as_ref();
            let implements = implements.filter(|implements| implements.service == service);
            if let Some(cell) = implements.and_then(|all| all.cells.get(index as usize)) {
                self.cell(comp, *cell, path.to_vec(), When::Always);
            }
        }
    }
}

/// Whether `secure` or `input` with this value makes a field one for passwords.
fn says(expr: &Expr) -> Says {
    let both = |all: Vec<Says>| match all.split_first() {
        Some((first, rest)) if rest.iter().all(|one| one == first) => *first,
        _ => Says::Unknown,
    };
    match &expr.kind {
        ExprKind::Const(Const::Bool(true)) => Says::Yes,
        ExprKind::Const(Const::Bool(false)) => Says::No,
        ExprKind::Variant(case, _) => {
            let passwords = [InputKind::Password as u32, InputKind::NewPassword as u32];
            match passwords.contains(case) {
                true => Says::Yes,
                false => Says::No,
            }
        }
        ExprKind::Cell(cell) => Says::Like(*cell),
        ExprKind::Block(_, Some(last)) => says(last),
        ExprKind::If(_, then, Some(or_else)) => both(vec![says(then), says(or_else)]),
        ExprKind::Match(_, arms) => both(arms.iter().map(|arm| says(&arm.body)).collect()),
        _ => Says::Unknown,
    }
}
