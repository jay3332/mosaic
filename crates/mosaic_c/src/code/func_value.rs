//! Functions as values: the constant of one without captures, and the struct of one with captures.

use std::fmt::Write;

use mosaic_ir::uses::Body;
use mosaic_ir::{FuncBody, FuncId, LocalId, TyId};

use super::function::{Shape, lower_shape, owner_named};
use crate::analysis::target;
use crate::context::{Cx, Param};
use crate::host::Host;
use crate::items::{Item, Needs};
use crate::types::layout::members;

impl<'p> Cx<'p> {
    /// How the function is called that a value of `func` has, and how `func` itself wants its parameters.
    fn call_shape(
        &self,
        host: &dyn Host,
        needs: &mut Needs,
        func: FuncId,
        ty: TyId,
    ) -> (Shape<'p>, Vec<Param>) {
        let mut shape = Shape::of(self, host, needs, func);
        let lent = vec![Param::Lent; shape.params.len()];
        let given = std::mem::replace(&mut shape.params, lent);
        shape.name = format!("{}_call", self.funcs[func]);
        shape.value = Some(ty);
        (shape, given)
    }

    /// Says that a function as a value comes later, for one that gives itself to others.
    pub(crate) fn declare_func_value(&self, out: &mut crate::file::Pieces, func: FuncId) {
        let mut needs = Needs::default();
        let Some(ty) = self.analysis.values.get(&func).copied() else {
            return;
        };
        let has_instance =
            self.has_instance(func) && out.host.instance_of(&mut needs, func).is_some();
        let text = if !has_instance {
            let fn_name = self.ty(&mut needs, ty);
            format!(
                "static const struct {fn_name}_data {}_value;\n",
                self.funcs[func]
            )
        } else if self.analysis.is_lambda(self.program, func) {
            return;
        } else {
            let (shape, _) = self.call_shape(out.host, &mut needs, func, ty);
            format!("static {};\n", shape.head(self, &mut needs))
        };
        out.need_all(self, &needs);
        out.push(&text);
    }

    /// Declares a function as a value without captures.
    pub(crate) fn define_func_value(&self, out: &mut crate::file::Pieces, func: FuncId) {
        let mut needs = Needs::default();
        let Some(ty) = self.analysis.values.get(&func).copied() else {
            return;
        };
        let (name, fn_name) = (self.funcs[func].clone(), self.ty(&mut needs, ty).to_owned());
        let instance = if self.has_instance(func) {
            out.host.instance_of(&mut needs, func)
        } else {
            None
        };
        if self.analysis.is_lambda(self.program, func) {
            needs.add(Item::Func(func));
            out.need_all(self, &needs);
            out.push(&format!(
                "static const struct {fn_name}_data {name}_value = {{MOS_FN_STATIC, {name}}};\n"
            ));
            return;
        }
        let f = &self.program.funcs[func];
        if !matches!(f.body, FuncBody::Expr(_) | FuncBody::Kernel(_))
            && let Some(code) = self.wrappers.get(&func)
        {
            let host = out.host;
            let shape = Shape {
                name: format!("{name}_call"),
                func: None,
                locals: &code.locals,
                captures: 0,
                params: vec![Param::Lent; f.params as usize],
                value: Some(ty),
                instance: None,
                ret: f.ret,
                is_async: f.is_async,
                is_public: false,
            };
            let made = lower_shape(
                self,
                host,
                &shape,
                &code.expr,
                Body::Code(None, code),
                f.span,
                false,
            );
            needs.extend(&made.needs);
            out.problems.extend(made.problems);
            out.need_all(self, &needs);
            out.push_function(&made.text);
        } else {
            let (shape, given) = self.call_shape(out.host, &mut needs, func, ty);
            let head = shape.head(self, &mut needs);
            let (_, names) = shape.names();
            let mut args = Vec::new();
            let mut start = "  MOS_UNUSED(fn);\n".to_owned();
            if let Some(instance) = &instance {
                needs.add(Item::Closure(func));
                start.clear();
                args.push(format!("((const {name}_data *)fn)->{}", instance.name));
            }
            for (p, (name, how)) in names.iter().zip(&given).enumerate() {
                let ty = shape.locals[shape.local(p)].ty;
                let place = if self.layouts.get(ty).by_pointer() {
                    format!("*{name}")
                } else {
                    name.clone()
                };
                args.push(if *how == Param::Given {
                    self.copy(&mut needs, ty, &place)
                } else {
                    name.clone()
                });
            }
            let mut unused = "";
            if f.is_async && !self.is_unit(f.ret) {
                args.push("out".into());
            } else if f.is_async {
                unused = "  MOS_UNUSED(out);\n";
            }
            needs.add(Item::Func(target(self.program, func)));
            out.need_all(self, &needs);
            let give = if self.is_unit(f.ret) && !f.is_async {
                ""
            } else {
                "return "
            };
            let callee = &self.funcs[target(self.program, func)];
            let mut call = format!("{callee}({})", args.join(", "));
            if let (Some(of), true) = (&instance, f.is_async) {
                // When nobody waits for it, it belongs to the instance and not to whoever calls.
                let name = &of.name;
                let around = (out.host.for_function(func))
                    .map_or(String::new(), |host| host.prologue(&mut needs, "self"));
                start += &format!("  {} = {};\n{around}", of.param(), args[0]);
                call = format!("mos_task_of({}, {call})", owner_named(name));
                out.need_all(self, &needs);
            }
            out.push(&format!(
                "static {head} {{\n{start}{unused}  {give}{call};\n}}\n"
            ));
        }
        if instance.is_none() {
            out.push(&format!(
                "static const struct {fn_name}_data {name}_value = {{MOS_FN_STATIC, {name}_call}};\n"
            ));
        }
    }

    /// The names of the captures in the struct of a function value.
    pub(crate) fn capture_names(&self, func: FuncId) -> Vec<String> {
        let f = &self.program.funcs[func];
        let of = |i: u32| f.locals[LocalId(i)].name.as_str();
        let named: Vec<&str> = ["fn"]
            .into_iter()
            .chain((0..f.captures).map(|i| if of(i).is_empty() { "it" } else { of(i) }))
            .collect();
        members(named.into_iter()).split_off(1)
    }

    /// Declares the struct of a function value with captures.
    pub(crate) fn define_closure(&self, out: &mut crate::file::Pieces, func: FuncId) {
        let mut needs = Needs::default();
        let Some(ty) = self.analysis.values.get(&func).copied() else {
            return;
        };
        let (name, fn_name) = (&self.funcs[func], self.ty(&mut needs, ty).to_owned());
        let f = &self.program.funcs[func];
        let mut text = format!("typedef struct {name}_data {{\n  struct {fn_name}_data fn;\n");
        if self.has_instance(func)
            && let Some(instance) = out.host.instance_of(&mut needs, func)
        {
            _ = writeln!(text, "  {};", instance.param());
        }
        for (i, field) in self.capture_names(func).iter().enumerate() {
            let ty = f.locals[LocalId(i as u32)].ty;
            _ = writeln!(text, "  {} {field};", self.ty(&mut needs, ty));
        }
        _ = writeln!(text, "}} {name}_data;");
        out.need_all(self, &needs);
        out.push(&text);
    }

    /// Writes what ends a function value with captures.
    pub(crate) fn define_closure_kind(&self, out: &mut crate::file::Pieces, func: FuncId) {
        let mut needs = Needs::default();
        needs.add(Item::Closure(func));
        let (name, f) = (&self.funcs[func], &self.program.funcs[func]);
        let (mut text, mut drops, mut sees) = (String::new(), String::new(), String::new());
        if self.has_instance(func)
            && let Some(instance) = out.host.instance_of(&mut needs, func)
        {
            let frame = instance.frame_of(&format!("c->{}", instance.name));
            _ = writeln!(drops, "  mos_frame_drop({frame});");
            let can_be_part = f.owner.map_or_else(
                || {
                    (self.analysis.values.get(&func))
                        .is_some_and(|ty| self.circles.has_type(&self.layouts, *ty))
                },
                |(comp, _)| self.circles.has_comp(comp),
            );
            if can_be_part {
                _ = writeln!(sees, "  mos_see(v, {frame}, mos_frame_visit);");
            }
        }
        for (i, field) in self.capture_names(func).iter().enumerate() {
            let ty = f.locals[LocalId(i as u32)].ty;
            if let Some(drop) = self.drop(&mut needs, ty, &format!("c->{field}")) {
                _ = writeln!(drops, "  {drop};");
            }
            if let Some(see) = self.see(&mut needs, ty, &format!("c->{field}")) {
                _ = writeln!(sees, "  {see};");
            }
        }
        // The functions of one type are looked at together, so this one may have nothing.
        let see = if sees.is_empty() {
            "NULL".to_owned()
        } else {
            _ = write!(
                text,
                "static void {name}_visit(const void *fn, mos_visitor *v) {{\n  const {name}_data *c = (const {name}_data *)fn;\n{sees}}}\n"
            );
            format!("{name}_visit")
        };
        let drop = if drops.is_empty() {
            "NULL".to_owned()
        } else {
            _ = write!(
                text,
                "static void {name}_drop(void *fn) {{\n  {name}_data *c = ({name}_data *)fn;\n{drops}}}\n"
            );
            format!("{name}_drop")
        };
        let mark = if self.apart.is_empty() {
            String::new()
        } else if crate::background::can_be_shared(self, func) {
            needs.add(Item::WorkMark(func));
            format!(" MOS_FN_MARK({name}_mark)")
        } else {
            " MOS_FN_MARK(NULL)".into()
        };
        _ = writeln!(
            text,
            "MOS_LOCAL const mos_fn_kind {name}_kind = {{sizeof({name}_data), {drop}, {see}{mark}}};"
        );
        out.need_all(self, &needs);
        out.push(&text);
    }
}
