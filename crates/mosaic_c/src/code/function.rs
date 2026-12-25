//! Whole functions: their first line, their parameters, and the rounds of translating their body.

use std::fmt::Write;

use mosaic_base::{IndexVec, Span};
use mosaic_ir::uses::{Body, Uses};
use mosaic_ir::{
    Code, CompId, EnumId, Expr, ExprKind, FuncBody, FuncId, GlobalId, Local, LocalId, StructId,
    TyId,
};

use super::value::bit;
use super::{Aside, Dest, Fun, Key, Problem, Var, tidy};
use crate::analysis::target;
use crate::context::{Cx, Param};
use crate::host::{Host, Instance};
use crate::items::{Item, Needs, Op};
use crate::names::{self, Names};
use crate::types::layout::{Repr, members};

/// A piece of C, what it needs before it, and what is wrong with it.
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// The text.
    pub text: String,
    /// What has to come before.
    pub needs: Needs,
    /// What couldn't be translated.
    pub problems: Vec<Problem>,
}

/// Names of the frames that the code of a component is in, from the outside in, and of what the functions around it have.
pub(crate) const FRAMES: &[&str] = &[
    "self", "b", "b2", "b3", "b4", "b5", "b6", "b7", "f", "cx", "data", "dirty", "before",
    "parent", "pos",
];

/// How a function is called.
pub(super) struct Shape<'p> {
    pub name: String,
    /// The function that has the captures.
    pub func: Option<FuncId>,
    pub locals: &'p IndexVec<LocalId, Local>,
    pub captures: u32,
    pub params: Vec<Param>,
    /// Its type, for one that is only used as a value: it gets that value as its first parameter.
    pub value: Option<TyId>,
    /// The instance it runs in. A function value has it among its captures.
    pub instance: Option<Instance>,
    pub ret: TyId,
    pub is_async: bool,
    /// Other files use it.
    pub is_public: bool,
}

impl<'p> Shape<'p> {
    pub fn of(cx: &Cx<'p>, host: &dyn Host, needs: &mut Needs, func: FuncId) -> Self {
        let f = &cx.program.funcs[func];
        Self {
            name: cx.funcs[func].clone(),
            func: Some(func),
            locals: &f.locals,
            captures: f.captures,
            params: cx.params(func).to_vec(),
            value: cx
                .analysis
                .is_lambda(cx.program, func)
                .then(|| cx.analysis.values[&func]),
            instance: if cx.has_instance(func) {
                host.instance_of(needs, func)
            } else {
                None
            },
            ret: f.ret,
            is_async: f.is_async,
            is_public: cx.is_public(func),
        }
    }

    /// Whether it is a function value with something in it.
    pub fn has_data(&self) -> bool {
        self.captures > 0 || (self.value.is_some() && self.instance.is_some())
    }

    /// The local of a parameter.
    pub fn local(&self, param: usize) -> LocalId {
        LocalId(self.captures + param as u32)
    }

    /// Names of the parameters.
    pub(super) fn names(&self) -> (Names, Vec<String>) {
        let mut names = Names::default();
        // `fn` is the function value, `c` the same with what it captures, and `out` gets the result of a task.
        if self.value.is_some() || self.is_async {
            ["fn", "c", "out"]
                .iter()
                .for_each(|name| names.reserve(name));
        }
        if self.instance.is_some() {
            FRAMES.iter().for_each(|name| names.reserve(name));
        }
        let of = |p: usize| match self.locals[self.local(p)].name.as_str() {
            "" => "it".to_owned(),
            name => names::local(name),
        };
        let all = (0..self.params.len())
            .map(|p| names.unique(of(p)))
            .collect();
        (names, all)
    }

    /// `int32_t f_add(int32_t a, int32_t b)`
    pub fn head(&self, cx: &Cx, needs: &mut Needs) -> String {
        let (_, names) = self.names();
        let mut all = Vec::new();
        if let Some(ty) = self.value {
            all.push(format!("const struct {}_data *fn", cx.ty(needs, ty)));
        }
        if let (Some(instance), None) = (&self.instance, self.value) {
            all.push(instance.param());
        }
        for (p, name) in names.iter().enumerate() {
            let ty = self.locals[self.local(p)].ty;
            all.push(match self.params[p] {
                Param::Lent => format!("{}{name}", cx.param_ty(needs, ty)),
                Param::Given => format!("{} {name}", cx.ty(needs, ty)),
                Param::Changed => format!("{} *{name}", cx.ty(needs, ty)),
            });
        }
        let result = if self.is_async {
            if self.value.is_some() || !cx.is_unit(self.ret) {
                all.push(format!("{} *out", cx.ty(needs, self.ret)));
            }
            "mos_task *".to_owned()
        } else {
            cx.result_ty(needs, self.ret)
        };
        let all = if all.is_empty() {
            "void".to_owned()
        } else {
            all.join(", ")
        };
        format!("{result}{}({all})", self.name)
    }
}

/// The instance of a task that starts in a function with an instance of this name.
pub(super) fn owner_named(name: &str) -> &'static str {
    if name == "user" {
        "user"
    } else {
        "&self->inst"
    }
}

impl<'p> Cx<'p> {
    /// Whether a function is used by other files than the one it is in.
    pub(crate) fn is_public(&self, func: FuncId) -> bool {
        (self.options.develop && !self.has_lanes(func)) || self.options.exports.contains(&func)
    }

    /// The first line of a function, for a declaration.
    pub(crate) fn head(&self, host: &dyn Host, needs: &mut Needs, func: FuncId) -> String {
        Shape::of(self, host, needs, func).head(self, needs)
    }

    /// The function that a value without captures calls, unless what it does stands in the value's own function.
    pub(crate) fn behind_value(&self, func: FuncId) -> Option<FuncId> {
        self.analysis.values.get(&func)?;
        if self.analysis.is_lambda(self.program, func) {
            return Some(func);
        }
        (!self.wrappers.contains_key(&func)).then(|| target(self.program, func))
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
            let mut shape = Shape::of(self, out.host, &mut needs, func);
            let given = std::mem::replace(&mut shape.params, vec![Param::Lent; f.params as usize]);
            shape.name = format!("{name}_call");
            shape.value = Some(ty);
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
    pub(super) fn capture_names(&self, func: FuncId) -> Vec<String> {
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
        _ = writeln!(
            text,
            "MOS_LOCAL const mos_fn_kind {name}_kind = {{sizeof({name}_data), {drop}, {see}}};"
        );
        out.need_all(self, &needs);
        out.push(&text);
    }

    /// The function that gives a field its default value, for JSON.
    pub(crate) fn define_default(&self, out: &mut crate::file::Pieces, of: StructId, field: u32) {
        let f = &self.program.structs[of].fields[field as usize];
        if let Some(code) = &f.default {
            self.define_value(out, self.default_name(of, field), code, f.ty);
        }
    }

    /// The same for a part of a case.
    pub(crate) fn define_part_default(
        &self,
        out: &mut crate::file::Pieces,
        of: EnumId,
        case: u32,
        part: u32,
    ) {
        let declared = &self.program.enums[of].cases[case as usize];
        if let Some(code) = declared.default_of(part as usize) {
            let name = self.part_default_name(of, case, part);
            self.define_value(out, name, code, declared.payload[part as usize].1);
        }
    }

    /// A function without parameters that gives a value.
    fn define_value(&self, out: &mut crate::file::Pieces, name: String, code: &Code, ty: TyId) {
        let shape = Shape {
            name,
            func: None,
            locals: &code.locals,
            captures: 0,
            params: Vec::new(),
            value: None,
            instance: None,
            ret: ty,
            is_async: false,
            is_public: false,
        };
        let made = lower_shape(
            self,
            out.host,
            &shape,
            &code.expr,
            Body::Code(None, code),
            code.expr.span,
            false,
        );
        out.problems.extend(made.problems);
        out.need_all(self, &made.needs);
        out.push_function(&made.text);
    }

    /// Makes `T_decode`, which gives a `Result`.
    pub(crate) fn define_decode(&self, out: &mut crate::file::Pieces, result: TyId) {
        let mosaic_ir::Ty::Enum(id, _) = *self.program.types.get(self.layouts.base(result)) else {
            return;
        };
        let cases = &self.program.enums[id].cases;
        let (value, error) = (cases[0].payload[0].1, cases[1].payload[0].1);
        let mut needs = Needs::default();
        let name = self.ty(&mut needs, result).to_owned();
        let value_name = self.ty(&mut needs, value).to_owned();
        let error_name = self.ty(&mut needs, error).to_owned();
        let read = self.json_read_into(&mut needs, value, "value");
        let read = read
            .replace("(r, ", "(&reader, ")
            .replace("mos_json_null(r)", "mos_json_null(&reader)");
        let member = members(cases.iter().map(|c| c.name.as_str()));
        let function = self.op_name(result, Op::Decode);
        let (ok, bad) = (self.layouts.case_name(id, 0), self.layouts.case_name(id, 1));
        out.need_all(self, &needs);
        out.push(&format!(
            "static {name} {function}(mos_str text, uint8_t names) {{\n  \
             mos_reader reader;\n  {value_name} value = {{0}};\n  \
             bool ok = mos_json_start(&reader, text);\n  \
             reader.names = names;\n  \
             ok = ok && {read};\n  \
             mos_json_stop(&reader);\n  \
             if (ok) return ({name}){{.tag = {ok}, .as.{} = value}};\n  \
             return ({name}){{.tag = {bad}, .as.{} = ({error_name}){{reader.error.message, reader.error.path}}}};\n}}\n",
            member[0], member[1]
        ));
    }

    /// What has to be true for a value in `place` to be of a refinement type. A condition that would stop the program is false.
    pub(crate) fn accepts(
        &self,
        needs: &mut Needs,
        id: mosaic_ir::RefinedId,
        place: &str,
    ) -> String {
        let refined = &self.program.refined[id];
        let func = target(self.program, refined.condition);
        needs.add(Item::Func(func));
        let ty = refined.base;
        let arg = if self.params(func).first() == Some(&Param::Given) {
            self.copy(needs, ty, place)
        } else if self.layouts.get(ty).by_pointer() {
            crate::types::owners::address(place)
        } else {
            place.to_owned()
        };
        if self.analysis.stops[func] {
            needs.add(Item::Accepts(id));
            format!("{}_accepts({arg})", self.funcs[func])
        } else {
            format!("{}({arg})", self.funcs[func])
        }
    }

    pub(crate) fn define_accepts(&self, out: &mut crate::file::Pieces, id: mosaic_ir::RefinedId) {
        let refined = &self.program.refined[id];
        let func = target(self.program, refined.condition);
        let mut needs = Needs::default();
        needs.add(Item::Func(func));
        let ty = if self.params(func).first() == Some(&Param::Given) {
            self.ty(&mut needs, refined.base).to_owned()
        } else {
            self.param_ty(&mut needs, refined.base)
                .trim_end()
                .to_owned()
        };
        out.need_all(self, &needs);
        let name = &self.funcs[func];
        out.push(&format!("MOS_TRY({name}_accepts, {ty}, {name})\n"));
    }
}

/// Codes that only call a function which isn't written in Mosaic, for those that are used as values or are a part of a service.
pub(crate) fn wrappers(
    program: &mosaic_ir::Program,
    analysis: &crate::analysis::Analysis,
) -> crate::maps::HashMap<FuncId, Code> {
    let mut out = crate::maps::HashMap::default();
    let implemented = (program.comps.iter()).filter_map(|comp| comp.implements.as_ref());
    let methods = implemented.flat_map(|i| i.methods.iter());
    for id in analysis.values.keys().chain(methods).copied() {
        let f = &program.funcs[id];
        if !matches!(f.body, FuncBody::Intrinsic(_) | FuncBody::Extern(..)) {
            continue;
        }
        let args = (0..f.params)
            .map(|p| Expr::new(ExprKind::Local(LocalId(p)), f.locals[LocalId(p)].ty, f.span))
            .collect();
        let call = Expr::new(ExprKind::Call(id, Vec::new(), args), f.ret, f.span);
        let expr = if f.is_async {
            Expr::new(ExprKind::Await(Box::new(call)), f.ret, f.span)
        } else {
            call
        };
        out.insert(
            id,
            Code {
                locals: f.locals.clone(),
                expr,
                deps: mosaic_base::BitSet::new(),
                needs_size: false,
            },
        );
    }
    out
}

/// Translates a function that is written in Mosaic.
pub fn lower(cx: &Cx, host: &dyn Host, func: FuncId) -> Made {
    let f = &cx.program.funcs[func];
    let own = host.for_function(func);
    let host = own.as_deref().unwrap_or(host);
    let mut needs = Needs::default();
    let shape = Shape::of(cx, host, &mut needs, func);
    if let FuncBody::Intrinsic(name) = &f.body
        && crate::services::is_test_service(name.as_str())
    {
        return super::testing::service_function(cx, &shape, needs, func, name.as_str());
    }
    let (body, of) = match (&f.body, cx.wrappers.get(&func)) {
        (FuncBody::Expr(body), _) => (body, Body::Func(func)),
        (FuncBody::Intrinsic(_) | FuncBody::Extern(..), Some(code)) => {
            (&code.expr, Body::Code(None, code))
        }
        _ => return Made::default(),
    };
    let mut made = lower_shape(
        cx,
        host,
        &shape,
        body,
        of,
        f.span,
        cx.analysis.recursive[func],
    );
    needs.extend(&made.needs);
    if shape.has_data() {
        needs.add(Item::Closure(func));
    }
    made.needs = needs;
    if cx.has_instance(func) && shape.instance.is_none() {
        made.problems.push(Problem {
            span: f.span,
            text: "this function needs a component".into(),
        });
    }
    made
}

/// Translates a body into a function.
fn lower_shape<'p>(
    cx: &Cx<'p>,
    host: &dyn Host,
    shape: &Shape<'p>,
    body: &'p Expr,
    of: Body<'p>,
    span: Span,
    is_recursive: bool,
) -> Made {
    let uses = Uses::of(&cx.calls, of);
    let mut fun = Fun::new(cx, host, &uses, shape.locals, body, shape.ret);
    if shape.is_async {
        return super::task::lower(fun, shape, body);
    }
    loop {
        let head = shape.head(cx, &mut fun.needs);
        let params = fun.params(shape, false);
        fun.eval_to(body, &Dest::Return);
        fun.leave();
        if fun.again() {
            continue;
        }
        let is_on_lanes = shape.func.is_some_and(|func| cx.has_lanes(func));
        let mut text = format!(
            "{}{head} {{\n",
            if is_on_lanes {
                "MOS_LANES "
            } else if shape.is_public {
                ""
            } else {
                "static "
            }
        );
        fun.start(shape, &params, span, is_recursive, &mut text);
        if cx.is_unit(shape.ret) && fun.out.ends_with("\n  return;\n") {
            fun.out.truncate(fun.out.len() - "  return;\n".len());
            // The line that said where it comes from.
            let last = fun.out[..fun.out.len() - 1]
                .rfind('\n')
                .map_or(0, |i| i + 1);
            if fun.out[last..].starts_with('\u{1}') {
                fun.out.truncate(last);
            }
        } else if cx.is_unit(shape.ret) && fun.out == "  return;\n" {
            fun.out.clear();
        }
        text.push_str(&tidy::unread(&fun.out));
        text.push_str("}\n");
        return Made {
            text,
            needs: fun.needs,
            problems: fun.problems,
        };
    }
}

/// What a code of a component becomes in the C function that is written around it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Piece {
    /// The statements.
    pub aside: Aside,
    /// What has to come before the function.
    pub needs: Needs,
    /// What couldn't be translated.
    pub problems: Vec<Problem>,
}

/// Translates a code of a component. `write` evaluates it, or parts of it, and writes the statements that use the values. It can be called
/// several times, of which the last one counts.
pub(crate) fn piece<'p>(
    cx: &Cx<'p>,
    host: &dyn Host,
    comp: Option<CompId>,
    code: &'p Code,
    indent: usize,
    write: &mut dyn FnMut(&mut Fun<'_, 'p>),
) -> Piece {
    let uses = Uses::of(&cx.calls, Body::Code(comp, code));
    let mut fun = Fun::new(cx, host, &uses, &code.locals, &code.expr, code.expr.ty);
    loop {
        fun.indent = indent;
        FRAMES.iter().for_each(|name| fun.names.reserve(name));
        let ((), aside) = fun.aside(|f| {
            f.enter();
            write(f);
            f.leave();
        });
        if fun.again() {
            continue;
        }
        return Piece {
            aside,
            needs: fun.needs,
            problems: fun.problems,
        };
    }
}

/// The function that computes a constant when it is needed first.
pub(crate) fn lazy(cx: &Cx, host: &dyn Host, id: GlobalId) -> Made {
    let global = &cx.program.globals[id];
    let uses = Uses::of(&cx.calls, Body::Code(None, &global.value));
    let mut fun = Fun::new(
        cx,
        host,
        &uses,
        &global.value.locals,
        &global.value.expr,
        global.ty,
    );
    let name = &cx.globals[id];
    loop {
        fun.enter();
        fun.names.reserve("value");
        fun.names.reserve("made");
        let ty = cx.ty(&mut fun.needs, global.ty).to_owned();
        fun.eval_to(&global.value.expr, &Dest::Init("value".into()));
        fun.line("made = true;");
        fun.line("return &value;");
        fun.leave();
        if fun.again() {
            continue;
        }
        let text = format!(
            "{}const {ty} *{name}(void) {{\n  static {ty} value;\n  static bool made;\n  if (made) return &value;\n{}}}\n",
            if cx.options.develop { "" } else { "static " },
            tidy::unread(&fun.out)
        );
        return Made {
            text,
            needs: fun.needs,
            problems: fun.problems,
        };
    }
}

/// `const T *name(void)`, for other files.
pub(crate) fn lazy_head(cx: &Cx, needs: &mut Needs, id: GlobalId) -> String {
    format!(
        "const {} *{}(void)",
        cx.ty(needs, cx.program.globals[id].ty),
        cx.globals[id]
    )
}

impl<'p> Fun<'_, 'p> {
    /// Sets up the parameters and captures. In an async function, all of them live in the frame.
    pub(super) fn params(&mut self, shape: &Shape<'p>, is_async: bool) -> Vec<(LocalId, String)> {
        self.enter();
        let (names, all) = shape.names();
        self.names = names;
        if shape.captures > 0
            && let Some(func) = shape.func
        {
            let start = if is_async {
                format!("((const {}_data *)f->fn)", shape.name)
            } else {
                "c".into()
            };
            for (i, field) in self.cx.capture_names(func).into_iter().enumerate() {
                let place = format!("{start}->{field}");
                self.vars[LocalId(i as u32)] = Some(Var {
                    place,
                    slot: None,
                    born: u32::MAX,
                    is_pointer: false,
                    is_static: false,
                });
            }
        }
        let mut out = Vec::new();
        for (p, name) in all.into_iter().enumerate() {
            let id = shape.local(p);
            let ty = self.locals[id].ty;
            let layout = self.cx.layouts.get(ty);
            let key = Key::Local(id);
            let place = if is_async {
                let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
                self.choices.framed.insert(key);
                self.declare(&name, key, &c_type).0
            } else if shape.params[p] == Param::Changed
                || (shape.params[p] == Param::Lent && layout.by_pointer())
            {
                format!("*{name}")
            } else {
                name.clone()
            };
            let slot = match shape.params[p] {
                Param::Given | Param::Lent
                    if layout.counted && (is_async || shape.params[p] == Param::Given) =>
                {
                    Some(self.add_slot(ty, place.clone(), key, true))
                }
                Param::Changed if layout.counted => {
                    // The caller ends it, so it is in no scope.
                    let scopes = std::mem::take(&mut self.scopes);
                    let slot = self.add_slot(ty, place.clone(), key, true);
                    self.scopes = scopes;
                    Some(slot)
                }
                _ => None,
            };
            let is_pointer = !is_async && shape.params[p] == Param::Lent && layout.by_pointer();
            self.vars[id] = Some(Var {
                place,
                slot,
                born: if is_pointer { u32::MAX } else { self.waits },
                is_pointer,
                is_static: false,
            });
            out.push((id, name));
        }
        out
    }

    /// Writes what stands in front of the statements of a function.
    fn start(
        &mut self,
        shape: &Shape<'p>,
        params: &[(LocalId, String)],
        span: Span,
        is_recursive: bool,
        text: &mut String,
    ) {
        if is_recursive {
            _ = writeln!(text, "  MOS_CHECK_DEPTH({});", self.cx.at(span));
        }
        let host = self.host;
        let around = match &shape.instance {
            Some(_) => host.prologue(&mut self.needs, &self.out),
            None => String::new(),
        };
        let own = (shape.instance.as_ref()).map(|i| {
            (
                i,
                mentions(&self.out, &i.name) || mentions(&around, &i.name),
            )
        });
        if shape.value.is_some() {
            let is_used = own.as_ref().is_some_and(|(_, is_used)| *is_used);
            if shape.has_data() && (is_used || mentions(&self.out, "c")) {
                _ = writeln!(
                    text,
                    "  const {0}_data *c = (const {0}_data *)fn;",
                    shape.name
                );
            } else if !mentions(&self.out, "fn") {
                text.push_str("  MOS_UNUSED(fn);\n");
            }
        }
        match own {
            Some((instance, true)) if shape.value.is_some() => {
                _ = writeln!(text, "  {} = c->{};", instance.param(), instance.name);
            }
            Some((instance, false)) if shape.value.is_none() => {
                _ = writeln!(text, "  MOS_UNUSED({});", instance.name);
            }
            _ => {}
        }
        text.push_str(&around);
        for (_, name) in params {
            if !mentions(&self.out, name) {
                _ = writeln!(text, "  MOS_UNUSED({name});");
            }
        }
    }

    /// The bit of a local in [`super::value::Fx`], for the hosts of components.
    pub fn local_bit(id: LocalId) -> u64 {
        bit(id)
    }

    /// Whether the type of the result says that nothing comes back.
    pub(crate) fn gives_nothing(&self, ty: TyId) -> bool {
        matches!(self.cx.layouts.get(ty).repr, Repr::Unit)
    }
}

/// Whether a name stands in the text as a whole word.
pub(crate) fn mentions(text: &str, name: &str) -> bool {
    let is_part = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(name) {
        let (start, end) = (from + at, from + at + name.len());
        let is_member = start > 0 && (bytes[start - 1] == b'.' || text[..start].ends_with("->"));
        if !(start > 0 && is_part(bytes[start - 1]))
            && !bytes.get(end).is_some_and(|c| is_part(*c))
            && !is_member
        {
            return true;
        }
        from = end;
    }
    false
}
