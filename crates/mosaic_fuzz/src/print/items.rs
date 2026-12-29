//! Declarations.

use super::*;
use crate::program::SELF_TYPE;

/// Something in the braces of a trait or an `extend` with one.
#[derive(Clone, Copy)]
enum Member<'p> {
    /// `type Item: B`, and what it is if nobody says it.
    Asked(Id, &'p [Ask], Option<&'p Type>),
    /// `type Item = T`.
    Given(Id, &'p Type),
    /// A function or constant.
    Func(&'p Func),
}

impl<'p> Printer<'p> {
    pub(super) fn item(&mut self, item: &'p Item) {
        match item {
            Item::Type(def) => self.type_def(&self.program.types[*def]),
            Item::Func(func) => self.func(&self.program.funcs[*func]),
            Item::Const(name, ty, value) => {
                self.put("const ");
                self.name(*name);
                if let Some(ty) = ty {
                    self.put(": ");
                    self.ty(ty);
                }
                self.put(" = ");
                self.expr(value, 0);
            }
            Item::Trait(of) => {
                self.inside = Some(*of);
                let of = &self.program.traits[*of];
                self.put("trait ");
                self.name(of.name);
                self.bounds(&of.above);
                self.put(" ");
                let default = |id: &Id| {
                    let mut all = of.defaults.iter();
                    all.find(|(name, _)| name == id).map(|(_, ty)| ty)
                };
                let types = of.types.iter();
                let types = types.map(|(id, asks)| Member::Asked(*id, asks, default(id)));
                self.members(types.collect(), &of.funcs);
            }
            Item::Impl(of) => {
                let of = &self.program.impls[*of];
                self.put("extend");
                self.type_params(&of.params);
                self.put(" ");
                self.ty(&of.ty);
                self.put(": ");
                self.bound(of.of);
                self.put(" ");
                if let Bound::Trait(of) = of.of {
                    self.inside = Some(of);
                }
                // Half of the types that are the default anyway aren't written.
                let given = [(SELF_TYPE, of.ty.clone())];
                let is_default = |id: Id, ty: &Type| {
                    let mut all = self.program.traits.iter().flat_map(|of| &of.defaults);
                    all.any(|(name, default)| *name == id && default.with(&given) == *ty)
                };
                let types = (of.types.iter())
                    .filter(|(id, ty)| id % 2 == 0 || !is_default(*id, ty))
                    .map(|(id, ty)| Member::Given(*id, ty));
                let types = types.collect();
                self.members(types, &of.funcs);
            }
            Item::Part(part) => self.part(&self.program.parts[*part]),
            Item::Raw(text) => self.raw(text),
        }
        self.inside = None;
        self.put("\n");
    }

    /// What stands in a trait or an `extend` with one: first types, then the others.
    fn members(&mut self, mut all: Vec<Member<'p>>, funcs: &'p [usize]) {
        let program = self.program;
        all.extend(funcs.iter().map(|func| Member::Func(&program.funcs[*func])));
        self.braces(";", &all, |p, member| match *member {
            Member::Asked(id, asks, default) => {
                p.put("type ");
                p.name(id);
                p.bounds(asks);
                if let Some(ty) = default {
                    p.put(" = ");
                    p.ty(ty);
                }
            }
            Member::Given(id, ty) => {
                p.put("type ");
                p.name(id);
                p.put(" = ");
                p.ty(ty);
            }
            Member::Func(func) => p.func(func),
        });
    }

    /// `: A + B<Item = int>`, or nothing.
    fn bounds(&mut self, asks: &[Ask]) {
        for (i, ask) in asks.iter().enumerate() {
            self.put(if i == 0 { ": " } else { " + " });
            self.bound(ask.of);
            if ask.types.is_empty() {
                continue;
            }
            self.put("<");
            self.list(&ask.types, |p, (id, known)| {
                p.name(*id);
                match known {
                    Known::Is(ty) => {
                        p.put(" = ");
                        p.ty(ty);
                    }
                    Known::Has(asks) => p.bounds(asks),
                }
            });
            self.put(">");
        }
    }

    /// A type parameter with its bounds.
    fn type_param(&mut self, id: Id, bound: Option<Bound>) {
        self.name(id);
        let program = self.program;
        match (program.asks.iter().find(|(of, _)| *of == id), bound) {
            (Some((_, asks)), _) => self.bounds(asks),
            (None, Some(bound)) => self.bounds(&[Ask::plain(bound)]),
            (None, None) => {}
        }
    }

    fn bound(&mut self, bound: Bound) {
        match bound {
            Bound::Equatable => self.put("Equatable"),
            Bound::Hashable => self.put("Hashable"),
            Bound::Comparable => self.put("Comparable"),
            Bound::Describable => self.put("Describable"),
            Bound::Trait(of) => self.name(self.program.traits[of].name),
        }
    }

    fn type_params(&mut self, params: &[Id]) {
        if !params.is_empty() {
            self.put("<");
            self.list(params, |p, id| p.type_param(*id, None));
            self.put(">");
        }
    }

    pub(super) fn default(&mut self, default: &'p Option<Expr>) {
        if let Some(value) = default {
            self.put(" = ");
            self.expr(value, 0);
        }
    }

    fn fields(&mut self, fields: &'p [Field]) {
        self.put("(");
        self.list(fields, |p, field| {
            if field.lent {
                p.put("mutating ");
            }
            if let Some(name) = field.name {
                p.name(name);
                p.put(": ");
            }
            p.ty(&field.ty);
            p.default(&field.default);
        });
        self.put(")");
    }

    fn type_def(&mut self, def: &'p TypeDef) {
        match &def.shape {
            Shape::Struct(fields) => {
                self.put("struct ");
                self.name(def.name);
                self.type_params(&def.params);
                self.put(" ");
                let all: Vec<_> = fields
                    .iter()
                    .map(Ok)
                    .chain(def.members.iter().map(Err))
                    .collect();
                self.put("{");
                self.depth += 1;
                for one in all {
                    self.line();
                    match one {
                        Ok(field) => {
                            self.name(field.name.expect("fields have names"));
                            self.put(": ");
                            self.ty(&field.ty);
                            self.default(&field.default);
                        }
                        Err(func) => self.func(&self.program.funcs[*func]),
                    }
                }
                self.depth -= 1;
                self.line();
                self.put("}");
            }
            Shape::Enum(cases) => {
                self.put("enum ");
                self.name(def.name);
                self.type_params(&def.params);
                self.put(" {");
                self.depth += 1;
                for (name, parts) in cases {
                    self.line();
                    self.put("case ");
                    self.name(*name);
                    if !parts.is_empty() {
                        self.fields(parts);
                    }
                }
                for func in &def.members {
                    self.line();
                    self.func(&self.program.funcs[*func]);
                }
                self.depth -= 1;
                self.line();
                self.put("}");
            }
            Shape::Refined(base, _, cond) => {
                self.put("type ");
                self.name(def.name);
                self.put(" = ");
                if let Some((item, count)) = def.shape.fixed_list() {
                    self.ty(item);
                    return self.put(&format!("[{count}]"));
                }
                self.ty(base);
                self.put(" where ");
                self.expr(cond, 1);
            }
        }
    }

    pub(super) fn func(&mut self, func: &'p Func) {
        if func.mode == Mode::Const {
            self.put("const ");
            self.name(func.name);
            // The trait says the type already, so half of those that are given don't.
            if !matches!(func.owner, Owner::Impl(_)) || func.name.is_multiple_of(2) {
                self.put(": ");
                self.ty(&func.result);
            }
            if let Some(Body::Expr(value)) = &func.body {
                self.put(" = ");
                self.expr(value, 0);
            }
            return;
        }
        if func.mode == Mode::Computed {
            self.put("computed ");
            self.name(func.name);
            self.put(": ");
            self.ty(&func.result);
            self.put(" = ");
            let Some(Body::Expr(e)) = &func.body else {
                panic!("a computed value is one expression")
            };
            self.expr(e, 0);
            return;
        }
        self.put(match func.mode {
            Mode::Static => "static ",
            Mode::Mutating => "mutating ",
            Mode::Async => "async ",
            Mode::Plain | Mode::Computed | Mode::Const => "",
        });
        self.put("func ");
        self.name(func.name);
        if !func.generics.is_empty() {
            self.put("<");
            self.list(&func.generics, |p, (id, bound)| p.type_param(*id, *bound));
            self.put(">");
        }
        self.fields(&func.params);
        if func.result != Type::Void {
            self.put(" -> ");
            self.ty(&func.result);
        }
        if let Some(needs) = &func.needs {
            if needs.is_empty() {
                self.put(" needs { }");
            } else {
                self.put(" needs { ");
                self.list(needs, |p, id| p.name(*id));
                self.put(" }");
            }
        }
        match &func.body {
            None => {}
            Some(Body::Expr(e)) => {
                self.put(" = ");
                self.expr(e, 0);
            }
            Some(Body::Block(block)) => {
                self.put(" ");
                self.block(block);
            }
        }
    }
}
