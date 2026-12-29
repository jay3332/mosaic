//! The inputs of an `async computed`, found in the text of the program.

use super::*;
use crate::walk::Visit;

/// A cell whose change starts an `async computed` again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Input {
    /// A member of the same component.
    Member(Id),
    /// A cell of a service.
    Shared(usize, Id),
    /// The value of a context.
    Context(usize),
}

struct Finds<'p> {
    program: &'p Program,
    part: usize,
    /// What the call can write, once that is known. Before that, computed values are always looked into.
    written: Option<&'p [Input]>,
    reads: Vec<Input>,
    writes: Vec<Input>,
    funcs: Vec<usize>,
    /// Computed values that aren't inputs themselves.
    replaced: Vec<Id>,
}

impl<'p> Finds<'p> {
    fn new(program: &'p Program, part: usize, written: Option<&'p [Input]>) -> Self {
        Self {
            program,
            part,
            written,
            reads: Vec::new(),
            writes: Vec::new(),
            funcs: Vec::new(),
            replaced: Vec::new(),
        }
    }

    fn is_service(&self, part: usize) -> bool {
        matches!(self.program.parts[part].kind, PartKind::Service(_))
    }

    fn read(&mut self, input: Input) {
        if !self.reads.contains(&input) {
            self.reads.push(input);
        }
    }

    fn follow(&mut self, func: usize) {
        if self.funcs.contains(&func) {
            return;
        }
        self.funcs.push(func);
        let program = self.program;
        let declared = &program.funcs[func];
        match &declared.body {
            Some(Body::Expr(e)) => self.walk_expr(e),
            Some(Body::Block(block)) => self.walk_block(block),
            None => {}
        }
        // A function of a trait can be any of those that implement it.
        if let Owner::Trait(of) = declared.owner {
            for i in &program.impls {
                if i.of == Bound::Trait(of) {
                    let like = |f: &&usize| {
                        program.name(program.funcs[**f].name) == program.name(declared.name)
                    };
                    if let Some(func) = i.funcs.iter().find(like) {
                        self.follow(*func);
                    }
                }
            }
        }
    }

    /// A computed value is an input itself, unless the call can write something that it is made from. Then what it names counts in its place.
    fn member(&mut self, id: Id) {
        if self.reads.contains(&Input::Member(id)) || self.replaced.contains(&id) {
            return;
        }
        let program = self.program;
        let mut members = program.parts[self.part].members.iter();
        let value = members.find_map(|member| match member {
            Member::Computed(of, _, value) if *of == id => Some(value),
            _ => None,
        });
        let Some(value) = value else {
            return self.read(Input::Member(id));
        };
        if let Some(written) = self.written {
            let mut sources = Self::new(program, self.part, None);
            sources.walk_expr(value);
            if !sources.reads.iter().any(|input| written.contains(input)) {
                return self.read(Input::Member(id));
            }
        }
        self.replaced.push(id);
        self.walk_expr(value);
    }
}

impl Visit for Finds<'_> {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            Kind::Member(id) => self.member(*id),
            Kind::Shared(part, id) => self.read(Input::Shared(*part, *id)),
            Kind::Consumed(part) => {
                if let PartKind::Context(..) = self.program.parts[*part].kind {
                    self.read(Input::Context(*part));
                }
            }
            // Functions of other services aren't looked into.
            Kind::Method { on, .. } if matches!(on.kind, Kind::Consumed(part) if self.is_service(part)) =>
                {}
            Kind::Call { func, .. } | Kind::Method { func, .. } | Kind::TypeCall { func, .. } => {
                self.follow(*func)
            }
            Kind::Computed(_, func) | Kind::FuncValue(func) => self.follow(*func),
            Kind::Lend(place) => {
                if let Root::State(id) = place.root {
                    self.writes.push(Input::Member(id));
                }
            }
            Kind::Const(id) => {
                if let Some(value) = self.program.constant(*id) {
                    self.walk_expr(value);
                }
            }
            _ => {}
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        if let Stmt::Assign(place, ..)
        | Stmt::Mutate { on: place, .. }
        | Stmt::MutateOwn { on: place, .. } = s
            && let Root::State(id) = place.root
        {
            self.writes.push(Input::Member(id));
        }
    }
}

/// The inputs of a call in a component.
pub(crate) fn inputs(program: &Program, part: usize, call: &Expr) -> Vec<Input> {
    let mut all = Finds::new(program, part, None);
    all.walk_expr(call);
    let mut finds = Finds::new(program, part, Some(&all.writes));
    finds.walk_expr(call);
    let mut reads = finds.reads;
    reads.retain(|r| !all.writes.contains(r));
    reads
}
