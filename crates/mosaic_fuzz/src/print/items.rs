//! Declarations.

use super::*;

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
                let of = &self.program.traits[*of];
                self.put("trait ");
                self.name(of.name);
                self.put(" ");
                self.funcs(&of.funcs);
            }
            Item::Impl(of) => {
                let of = &self.program.impls[*of];
                self.put("extend ");
                self.ty(&of.ty);
                self.put(": ");
                self.bound(of.of);
                self.put(" ");
                self.funcs(&of.funcs);
            }
            Item::Part(part) => self.part(&self.program.parts[*part]),
            Item::Raw(text) => self.raw(text),
        }
        self.put("\n");
    }

    fn funcs(&mut self, funcs: &'p [usize]) {
        self.braces(";", funcs, |p, func| p.func(&p.program.funcs[*func]));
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
            self.list(params, |p, id| p.name(*id));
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
            Mode::Plain | Mode::Computed => "",
        });
        self.put("func ");
        self.name(func.name);
        if !func.generics.is_empty() {
            self.put("<");
            self.list(&func.generics, |p, (id, bound)| {
                p.name(*id);
                if let Some(bound) = bound {
                    p.put(": ");
                    p.bound(*bound);
                }
            });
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
