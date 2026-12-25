//! Values that go into functions and types, and what comes out of them.

use mosaic_base::Span;
use mosaic_ir::{Expr, ExprKind, FuncId, Ty, TyId, TypeTable};

use super::flow::{Flow, SHOWN, To, Value, args};
use super::mark::{Mark, all_words, filled, find_args, has_params, holds_text};
use crate::decl::Source;

impl<'c> Flow<'c, '_> {
    pub fn field(&mut self, a: &'c Expr, index: u32) -> Value {
        let value = self.flow(a, &To::default());
        let Ty::Struct(id, _) = *self.c.kind(a.ty) else {
            return value.part(index as usize);
        };
        let field = &self.c.structs[id].ast.fields[index as usize];
        let (name, ty) = (
            field.name.span,
            self.program.structs[id].fields[index as usize].ty,
        );
        let mark = filled(self.c, ty, &self.written(&field.ty), &args(&value.mark));
        // A field of the type of a type parameter has what the value was made of.
        let from = if has_params(self.c, ty) {
            value.from
        } else {
            vec![name]
        };
        Value::new(mark, from)
    }

    /// Gives values to the fields of a type or a case. `declared` are the types with their marks and names.
    pub fn members(
        &mut self,
        values: &'c [Expr],
        declared: Vec<(TyId, Mark, Span)>,
        generics: usize,
        to: &To,
    ) -> Value {
        let mut known = args(&to.mark);
        known.resize(generics, Mark::None);
        let mut from = Vec::new();
        for (value, (ty, mark, name)) in values.iter().zip(declared) {
            let mark = filled(self.c, ty, &mark, &known);
            if has_params(self.c, ty) {
                let found = self.flow(value, &to.with(mark));
                find_args(self.c, ty, &found.mark, &mut known);
                from.extend(found.from);
            } else {
                self.give(value, &To::new(mark, name));
            }
        }
        Value::new(Mark::of_parts(known), from)
    }

    pub fn fields(&mut self, e: &'c Expr, values: &'c [Expr], to: &To) -> Value {
        let Ty::Struct(id, args) = self.c.kind(e.ty) else {
            self.all(values);
            return Value::default();
        };
        let ast = self.c.structs[*id].ast.fields.iter();
        let declared = ast.zip(&self.program.structs[*id].fields);
        let declared = declared
            .map(|(ast, field)| (field.ty, self.written(&ast.ty), ast.name.span))
            .collect();
        self.members(values, declared, args.len(), to)
    }

    pub fn payload(&mut self, e: &'c Expr, case: u32, values: &'c [Expr], to: &To) -> Value {
        let Ty::Enum(id, args) = self.c.kind(e.ty) else {
            self.all(values);
            return Value::default();
        };
        let declared = self.case(*id, case);
        self.members(values, declared, args.len(), to)
    }

    /// What a case of an enum has.
    pub fn case(&self, id: mosaic_ir::EnumId, case: u32) -> Vec<(TyId, Mark, Span)> {
        let types = self.program.enums[id].cases[case as usize].payload.iter();
        let Some(ast) = self.c.enums[id].ast else {
            // The events of a component as a type: nothing in it has a place in the source.
            return types.map(|(_, ty)| (*ty, Mark::None, SHOWN)).collect();
        };
        let ast = &ast.cases[case as usize];
        let written = ast.payload.iter().zip(types);
        written
            .map(|((name, written), (_, ty))| {
                let name = name.map_or(ast.name.span, |name| name.span);
                (*ty, self.written(written), name)
            })
            .collect()
    }

    // Calls

    pub fn call(
        &mut self,
        id: FuncId,
        on: Option<(TyId, Value)>,
        values: &'c [Expr],
        e: &'c Expr,
        to: &To,
    ) -> Value {
        if self.c.is_by(id)
            && let [text, by] = values
        {
            self.give(by, &To::default());
            let cases = self.c.cases_of(by.ty);
            let to = To {
                mark: Mark::Words,
                cases: Some(cases.unwrap_or_default().into()),
                ..to.clone()
            };
            return self.flow(text, &to);
        }
        if self.passes_text(id)
            && on.is_none()
            && let Some((text, others)) = values.split_first()
        {
            for (value, param) in others
                .iter()
                .zip(self.program.funcs[id].locals.iter().skip(1))
            {
                let to = To::new(self.mark_of_name(param.span), param.span);
                self.give(value, &to);
            }
            let all = all_words(self.c, text.ty);
            let is_wanted = to.mark.wants_more_than(&Mark::None);
            let wanted = if is_wanted { all.clone() } else { Mark::None };
            let value = self.flow(text, &to.with(wanted));
            let mark = if value.mark == all {
                all_words(self.c, e.ty)
            } else {
                Mark::None
            };
            return Value::new(mark, value.from);
        }
        let func = &self.program.funcs[id];
        let is_task = func.is_async && matches!(self.c.kind(e.ty), Ty::Task(_));
        let wanted = if is_task {
            to.mark.part(0)
        } else {
            to.mark.clone()
        };
        let mut known = vec![Mark::None; func.generics.len()];
        find_args(self.c, func.ret, &wanted, &mut known);
        let is_open = has_params(self.c, func.ret);
        // What the values of type parameters come from.
        let mut from = Vec::new();
        let mut params = func.locals.iter().skip(func.captures as usize);
        if let Some((ty, value)) = on {
            if let Some(this) = params.next() {
                find_args(self.c, this.ty, &value.mark, &mut known);
            }
            if holds_text(self.c, ty) {
                from.extend(value.from);
            }
        }
        for (value, param) in values.iter().zip(params) {
            let declared = self.mark_of_name(param.span);
            let mark = filled(self.c, param.ty, &declared, &known);
            if !has_params(self.c, param.ty) {
                self.give(value, &To::new(mark, param.span));
                continue;
            }
            // Something new in a list goes where the list goes, and that is where the place is that is changed.
            let place = if is_open {
                to.place
            } else {
                from.first().copied()
            };
            let wanted = To {
                mark,
                place,
                ..To::default()
            };
            let found = match &value.kind {
                ExprKind::Closure(func, captures) => self.closure(*func, captures, &wanted, &from),
                _ => self.flow(value, &wanted),
            };
            find_args(self.c, param.ty, &found.mark, &mut known);
            if !is_open && !from.is_empty() {
                let all = found.from.clone();
                for place in from.clone() {
                    self.goes(&all, place);
                }
            }
            from.extend(found.from);
        }
        let mark = filled(self.c, func.ret, &self.result(id), &known);
        let mark = if is_task {
            Mark::of_parts(vec![mark])
        } else {
            mark
        };
        if !is_open {
            from = self.name_of(id).into_iter().collect();
        }
        Value::new(mark, from)
    }

    /// A call of a service, whose function has `self` among its parameters or not.
    pub fn call_without_self(&mut self, id: FuncId, values: &'c [Expr]) -> Value {
        let func = &self.program.funcs[id];
        let skip = (func.params as usize).saturating_sub(values.len());
        for (value, param) in values.iter().zip(func.locals.iter().skip(skip)) {
            let to = To::new(self.mark_of_name(param.span), param.span);
            self.give(value, &to);
        }
        let mark = self.result(id);
        let mark = if func.is_async {
            Mark::of_parts(vec![mark])
        } else {
            mark
        };
        Value::new(mark, self.name_of(id).into_iter().collect())
    }

    /// Whether a function of the library gives something else that is made of the text that it is called on: `upper`, `slice`, `join`. Then it
    /// is as much for people as that text.
    fn passes_text(&self, id: FuncId) -> bool {
        let func = &self.program.funcs[id];
        let is_text =
            |ty: TyId| ty == TypeTable::STR || matches!(self.c.kind(ty), Ty::List(TypeTable::STR));
        self.c.modules[self.c.funcs[id].module].is_std
            && func.generics.is_empty()
            && (func.locals.iter().next()).is_some_and(|l| l.name == "self" && is_text(l.ty))
            && holds_text(self.c, func.ret)
    }

    /// A lambda, or a function as a value. `from` are the places of what its parameters get.
    pub fn closure(&mut self, id: FuncId, captures: &'c [Expr], to: &To, from: &[Span]) -> Value {
        let func = &self.program.funcs[id];
        for (value, local) in captures.iter().zip(&func.locals) {
            let value = self.flow(value, &To::default());
            if self.local_named(local.span).is_none() {
                self.name(local.span, &value);
            }
        }
        let count = func.params as usize;
        if !matches!(self.c.funcs[id].source, Source::None) {
            let mut marks: Vec<Mark> = Vec::with_capacity(count + 1);
            for param in func.locals.iter().take(count) {
                marks.push(self.mark_of_name(param.span));
            }
            marks.push(self.result(id));
            let from = self.name_of(id).into_iter().collect();
            return Value::new(Mark::of_parts(marks), from);
        }
        let params: Vec<Value> = (0..count)
            .map(|i| Value::new(to.mark.part(i), from.to_vec()))
            .collect();
        let ret = to.part(count);
        let ret = self.made(id, &params, ret);
        let mut marks: Vec<Mark> = params.into_iter().map(|p| p.mark).collect();
        marks.push(ret.mark);
        Value::new(Mark::of_parts(marks), ret.from)
    }

    /// A captured variable has the name of the one outside, and is the same place.
    pub fn local_named(&self, name: Span) -> Option<Span> {
        self.locals.iter().map(|l| l.span).find(|s| *s == name)
    }
}
