//! What instances get from around them: contexts, services, and the values of the theme.

use std::fmt::Write;

use mosaic_ir::{CompId, ContextId, FuncBody, FuncId, LocalId, ServiceId, TokenId};

use super::plan::{How, LinkTo, Piece, Plan};
use super::text::Text;
use super::{Views, declared};
use crate::code::Dest;
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::types::owners::address;

/// What a stand-in takes from the views that it stands for.
const SIZES: [mosaic_abi::PropId; 6] = [
    mosaic_abi::PropId::Width,
    mosaic_abi::PropId::Height,
    mosaic_abi::PropId::MinWidth,
    mosaic_abi::PropId::MaxWidth,
    mosaic_abi::PropId::MinHeight,
    mosaic_abi::PropId::MaxHeight,
];

impl<'c, 'p> Views<'c, 'p> {
    // Contexts -----------------------------------------------------------------------------------------------------------

    /// The struct of a context, its value outside of any `provide`, and how to find and leave it.
    pub(super) fn define_context(&self, out: &mut Pieces, id: ContextId) {
        let cx = self.cx;
        let of = &cx.program.contexts[id];
        let name = &self.context_names[id];
        let mut t = Text::new(self);
        t.indent = 2;
        let c_type = cx.ty(&mut t.needs, of.ty).to_owned();
        let given = cx.param_ty(&mut t.needs, of.ty);
        let by = if cx.layouts.get(of.ty).by_pointer() {
            "&"
        } else {
            ""
        };
        let has = if self.needs_flag(of.ty) {
            "  bool has;\n"
        } else {
            ""
        };
        let default = &of.default;
        if cx.is_unit(default.expr.ty) {
            // Without a value of its own, it stops the program.
            t.code_in(self, None, default, &mut |f| {
                f.eval_to(&default.expr, &Dest::None)
            });
        } else {
            let value = t.value_in(self, None, default, &default.expr, "value");
            t.line(&format!("c->value = {};", value.text));
        }
        let ask = match self.number(LinkTo::Context(id)) {
            Some(number) => format!(
                "  const void *found = mos_provided(up, pos, {number});\n  if (found) {{\n    {name} *c = (void *)(uintptr_t)found;\n    mos_keep(c->owner);\n    return c;\n  }}\n"
            ),
            None => "  MOS_UNUSED(up), MOS_UNUSED(pos);\n".into(),
        };
        let text = format!(
            "typedef struct {name} {{
  mos_source source;
  mos_frame *owner;
  mos_inst *in;
  {given}(*get)(mos_inst *in);
  {};
{has}}} {name};
MOS_LOCAL {name} *{name}_use(mos_frame *up, uint32_t pos) {{
{ask}  static {name} outside, *c = &outside;
  static bool made;
  if (!made) {{
    made = true;
{}  }}
  return c;
}}
MOS_LOCAL {given}{name}_get({name} *c) {{ return c->get ? c->get(c->in) : {by}c->value; }}
MOS_LOCAL void {name}_leave({name} *c) {{
  if (c->owner) mos_frame_drop(c->owner);
}}
",
            declared(&c_type, "value"),
            t.out
        );
        out.problems.extend(t.problems);
        out.need_all(cx, &t.needs);
        out.push_function(&text);
    }

    /// The function that gives a value that an instance provides.
    pub(super) fn get_context(&self, plan: &Plan<'p>, pos: u32) -> String {
        let mut name = String::new();
        super::codes::each_provide(&plan.frames[0].views, &mut |piece| {
            if piece.pos == pos {
                name = format!("{}_{}_given", plan.name, piece.name);
            }
        });
        name
    }

    // Services -----------------------------------------------------------------------------------------------------------

    /// The struct with which others know a service.
    pub(super) fn service_ty(&self, needs: &mut Needs, service: ServiceId) -> String {
        match self.only(service) {
            Some(plan) => {
                needs.add(Item::InstName(plan.id));
                plan.name.clone()
            }
            None => {
                needs.add(Item::Calls(service));
                self.service_names[service].clone()
            }
        }
    }

    pub(super) fn use_name(&self, service: ServiceId) -> String {
        format!("{}_use", self.service_names[service])
    }

    pub(super) fn use_head(&self, needs: &mut Needs, service: ServiceId) -> String {
        let ty = self.service_ty(needs, service);
        format!(
            "{ty} *{}(mos_frame *up, uint32_t pos)",
            self.use_name(service)
        )
    }

    /// The name of a cell or function in the table of a service.
    pub(super) fn service_member(&self, service: ServiceId, n: u32, is_cell: bool) -> &str {
        let (cells, methods) = &self.members[service];
        if is_cell {
            &cells[n as usize]
        } else {
            &methods[n as usize]
        }
    }

    /// The instance of a service that the whole program uses, for code that is in no component.
    pub(super) fn whole(&self, needs: &mut Needs, service: ServiceId) -> Option<String> {
        self.found(needs, service, "NULL, 0")
    }

    /// The instance of a service that something at a place of the tree sees.
    pub(super) fn found(
        &self,
        needs: &mut Needs,
        service: ServiceId,
        place: &str,
    ) -> Option<String> {
        if self.implementations[service].is_empty() {
            return None;
        }
        needs.add(Item::Service(service));
        Some(format!("{}({place})", self.use_name(service)))
    }

    /// Calls a function of such an instance for the library, with what it lends.
    pub(super) fn call_whole(
        &self,
        needs: &mut Needs,
        service: ServiceId,
        method: u32,
        pointer: &str,
        args: &[&str],
    ) -> Option<String> {
        let cx = self.cx;
        let Some(plan) = self.only(service) else {
            needs.add(Item::Calls(service));
            let name = self.service_member(service, method, false);
            let mut all = vec![format!("&{pointer}->inst")];
            all.extend(args.iter().map(|arg| (*arg).to_owned()));
            return Some(format!("{pointer}->calls->{name}({})", all.join(", ")));
        };
        let func = plan.comp.implements.as_ref()?.methods[method as usize];
        let func = crate::analysis::target(cx.program, func);
        needs.add(Item::Func(func));
        needs.add(Item::Inst(plan.id));
        let f = &cx.program.funcs[func];
        let mut all: Vec<String> = cx
            .has_instance(func)
            .then(|| pointer.to_owned())
            .into_iter()
            .collect();
        for (p, (param, arg)) in cx.params(func).iter().zip(args).enumerate() {
            let ty = f.locals[LocalId(f.captures + p as u32)].ty;
            all.push(if *param == crate::context::Param::Given {
                cx.copy(needs, ty, arg)
            } else {
                (*arg).to_owned()
            });
        }
        Some(format!("{}({})", cx.funcs[func], all.join(", ")))
    }

    /// The function that finds a service.
    pub(super) fn define_use(&self, out: &mut Pieces, service: ServiceId) {
        let cx = self.cx;
        let program = cx.program;
        let of = &program.services[service];
        let mut t = Text::new(self);
        let head = self.use_head(&mut t.needs, service);
        let name = &self.service_names[service];
        let ty = self.service_ty(&mut t.needs, service);
        if let Some(number) = self.number(LinkTo::Service(service)) {
            t.line(&format!(
                "const void *found = mos_provided(up, pos, {number});"
            ));
            t.line(&format!("if (found) return ({ty} *)(uintptr_t)found;"));
        } else {
            t.line("MOS_UNUSED(up), MOS_UNUSED(pos);");
        }
        if self.roots.tests.is_some() {
            return self.define_test_use(out, t, service, &head, &ty);
        }
        let app = self.roots.app(program);
        let provided = (app.iter().flat_map(|app| &app.provides)).find(|(s, _)| *s == service);
        let comp = provided.map(|(_, p)| p.comp).or(of.default);
        let Some(plan) = comp.and_then(|comp| self.plan_of(comp)) else {
            // Only what views provide counts, and the checker saw that there is always one.
            t.line(&format!(
                "mos_stop(\"service.none\", \"\", 0, {});",
                cx.at(of.span)
            ));
            out.need_all(cx, &t.needs);
            out.push_function(&format!("static {head} {{\n{}}}\n", t.out));
            return;
        };
        t.need(Item::Frame(plan.id, 0));
        t.need(Item::Inst(plan.id));
        t.line(&format!("if ({name}_made) return {name}_made;"));
        t.line("static bool starts;");
        let what = format!(
            "the implementation of `{}` needs itself to be made, through the services that it uses",
            of.name
        );
        t.line(&format!(
            "if (starts) mos_stop(\"service.cycle\", {}, {}, {});",
            crate::code::quoted(&what),
            what.len(),
            cx.at(plan.comp.span)
        ));
        t.line("starts = true;");
        let mut args = vec!["NULL".to_owned(), "0".to_owned()];
        let props = provided.map_or(&[][..], |(_, p)| &p.props);
        let values: Vec<_> = (props.iter())
            .map(|(cell, code)| {
                let name = plan.comp.cells[*cell].name.as_str();
                (*cell, t.value_in(self, None, code, &code.expr, name))
            })
            .collect();
        args.extend(plan.arguments(self, &mut t, |cell| {
            (values.iter().find(|(c, _)| *c == cell)).map(|(_, value)| value.text.clone())
        }));
        t.line(&format!(
            "{} *self = {}({});",
            plan.name,
            plan.new,
            args.join(", ")
        ));
        t.line("starts = false;");
        t.line(&format!("mos_global_add(&self->inst, &{name}_made);"));
        t.line(&format!("{name}_made = self;"));
        t.line(&format!("return {name}_made;"));
        out.problems.append(&mut t.problems);
        out.need_all(cx, &t.needs);
        out.push_function(&format!(
            "static void *{name}_made;\nstatic {head} {{\n{}}}\n",
            t.out
        ));
    }

    /// The same in a program for tests, where the core looks at what the levels around give.
    fn define_test_use<'v>(
        &'v self,
        out: &mut Pieces,
        mut t: Text<'v, 'c, 'p>,
        service: ServiceId,
        head: &str,
        ty: &str,
    ) {
        let cx = self.cx;
        let of = &cx.program.services[service];
        let plan = of.default.and_then(|comp| self.plan_of(comp));
        t.line(&format!(
            "mos_test_service *found_at = mos_test_use(up, pos, {}, {}, {});",
            service.0,
            crate::code::quoted(of.name.as_str()),
            cx.at(plan.map_or(of.span, |plan| plan.comp.span))
        ));
        match plan {
            Some(plan) => {
                t.need(Item::Frame(plan.id, 0));
                t.need(Item::Inst(plan.id));
                let mut args = vec!["found_at->up".to_owned(), "0".to_owned()];
                args.extend(plan.arguments(self, &mut t, |_| None));
                t.line(&format!(
                    "if (!found_at->made) mos_test_made(found_at, &{}({})->inst);",
                    plan.new,
                    args.join(", ")
                ));
            }
            None => {
                let what = format!("nothing provides the service `{}`", of.name);
                t.line(&format!(
                    "if (!found_at->made) mos_stop_text(\"program.unsupported\", {}, {});",
                    crate::code::quoted(&what),
                    cx.at(of.span)
                ));
            }
        }
        t.line(&format!("return ({ty} *)(void *)found_at->made;"));
        out.problems.append(&mut t.problems);
        out.need_all(cx, &t.needs);
        out.push_function(&format!("static {head} {{\n{}}}\n", t.out));
    }

    /// The type of a function in the table of a service: `mos_str (*name)(mos_inst *i, …)`. Everything is lent to it.
    fn method_head(&self, needs: &mut Needs, func: FuncId, name: &str) -> String {
        let cx = self.cx;
        let f = &cx.program.funcs[func];
        let mut params = vec!["mos_inst *i".to_owned()];
        for p in 0..f.params {
            let ty = f.locals[LocalId(f.captures + p)].ty;
            params.push(format!("{}a{p}", cx.param_ty(needs, ty)));
        }
        let ret = if f.is_async {
            if !cx.is_unit(f.ret) {
                params.push(declared(cx.ty(needs, f.ret), "*out"));
            }
            "mos_task *".to_owned()
        } else {
            cx.result_ty(needs, f.ret)
        };
        format!("{ret}{name}({})", params.join(", "))
    }

    fn cell_head(&self, needs: &mut Needs, service: ServiceId, n: u32, name: &str) -> String {
        let ty = self.cx.program.services[service].cells[n as usize].1;
        format!("{}{name}(mos_inst *i)", self.cx.param_ty(needs, ty))
    }

    /// The table of a service that has several implementations, and the first fields that all of these have.
    pub(super) fn define_calls(&self, out: &mut Pieces, service: ServiceId) {
        let cx = self.cx;
        let name = &self.service_names[service];
        let of = &cx.program.services[service];
        let mut needs = Needs::default();
        let mut lines = String::new();
        for n in 0..of.cells.len() as u32 {
            let member = format!("(*{})", self.service_member(service, n, true));
            _ = writeln!(
                lines,
                "  {};",
                self.cell_head(&mut needs, service, n, &member)
            );
        }
        let first = self.implementations[service].first().copied();
        let implements = first.and_then(|c| cx.program.comps[c].implements.as_ref());
        for n in 0..of.methods.len() as u32 {
            let func = implements.map_or(of.methods[n as usize], |i| i.methods[n as usize]);
            let member = format!("(*{})", self.service_member(service, n, false));
            _ = writeln!(lines, "  {};", self.method_head(&mut needs, func, &member));
        }
        if lines.is_empty() {
            lines.push_str("  char empty;\n");
        }
        out.need_all(cx, &needs);
        out.push(&format!(
            "typedef struct {name}_calls {{\n{lines}}} {name}_calls;\ntypedef struct {name} {{\n  mos_inst inst;\n  const {name}_calls *calls;\n  mos_source source;\n}} {name};\n"
        ));
    }

    /// The table for one implementation.
    pub(super) fn define_table(&self, out: &mut Pieces, comp: CompId) {
        let cx = self.cx;
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let Some(implements) = &plan.comp.implements else {
            return;
        };
        let service = implements.service;
        let mut needs = Needs::default();
        needs.add(Item::Calls(service));
        needs.add(Item::Inst(comp));
        let name = &plan.name;
        let (mut text, mut entries) = (String::new(), Vec::new());
        for (n, cell) in implements.cells.iter().enumerate() {
            let member = self.service_member(service, n as u32, true);
            let own = format!("{name}_read_{member}");
            let head = self.cell_head(&mut needs, service, n as u32, &own);
            let of = &plan.cells[*cell];
            let ty = plan.comp.cells[*cell].ty;
            let value = match of.how {
                How::Stored => {
                    let place = format!("(({name} *)i)->{}", of.field);
                    if cx.layouts.get(ty).by_pointer() {
                        address(&place)
                    } else {
                        place
                    }
                }
                _ => {
                    needs.add(Item::Computed(comp, *cell));
                    format!("{}(({name} *)i)", of.get)
                }
            };
            _ = writeln!(text, "static {head} {{ return {value}; }}");
            entries.push(format!(".{member} = {own}"));
        }
        for (n, func) in implements.methods.iter().enumerate() {
            // One of the runtime library that nobody calls has no place in the table, so a system without it can run the program.
            if matches!(cx.program.funcs[*func].body, FuncBody::Intrinsic(_))
                && !cx.services.is_called(service, n as u32)
            {
                continue;
            }
            let member = self.service_member(service, n as u32, false);
            let own = format!("{name}_call_{member}");
            let head = self.method_head(&mut needs, *func, &own);
            let callee = crate::analysis::target(cx.program, *func);
            needs.add(Item::Func(callee));
            let f = &cx.program.funcs[*func];
            let mut args = Vec::new();
            let has_instance = cx.has_instance(callee);
            if has_instance {
                args.push(format!("({name} *)i"));
            }
            for (p, param) in cx.params(callee).iter().enumerate() {
                let ty = f.locals[LocalId(f.captures + p as u32)].ty;
                let given = format!("a{p}");
                args.push(if *param != crate::context::Param::Given {
                    given
                } else if cx.layouts.get(ty).by_pointer() {
                    cx.copy(&mut needs, ty, &format!("*{given}"))
                } else {
                    cx.copy(&mut needs, ty, &given)
                });
            }
            if f.is_async && !cx.is_unit(f.ret) {
                args.push("out".into());
            }
            let gives = f.is_async || !(cx.is_unit(f.ret) || cx.is_never(f.ret));
            let unused = if has_instance { "" } else { "MOS_UNUSED(i); " };
            _ = writeln!(
                text,
                "static {head} {{ {unused}{}{}({}); }}",
                if gives { "return " } else { "" },
                cx.funcs[callee],
                args.join(", ")
            );
            entries.push(format!(".{member} = {own}"));
        }
        if entries.is_empty() {
            entries.push("0".into());
        }
        out.need_all(cx, &needs);
        out.push(&format!(
            "{text}static const {}_calls {name}_calls = {{{}}};\n",
            self.service_names[service],
            super::style::wrapped(&entries)
        ));
    }

    // The theme ----------------------------------------------------------------------------------------------------------

    /// The values of a token for code, by the number of the theme.
    pub(super) fn define_token(&self, out: &mut Pieces, token: TokenId) {
        let cx = self.cx;
        let program = cx.program;
        let ty = program.tokens[token].ty;
        let name = format!("{}_values", self.sheet.token_names[token]);
        let mut needs = Needs::default();
        let mut before = Vec::new();
        let c_type = cx.ty(&mut needs, ty).to_owned();
        let values: Vec<String> = (program.themes.iter())
            .map(|theme| {
                let value = &theme.values[token];
                if !cx.is_static(value) {
                    out.problems.push(crate::code::Problem {
                        span: value.span,
                        text: "the value of this token isn't known before the program runs".into(),
                    });
                    return "0".into();
                }
                cx.initial(&mut needs, &mut before, &name, value)
            })
            .collect();
        out.need_all(cx, &needs);
        before.iter().for_each(|text| out.push(text));
        out.push(&format!(
            "static const {} = {{{}}};\n",
            declared(&c_type, &format!("{name}[]")),
            super::style::wrapped(&values)
        ));
    }

    // The box that stands in for a root view -----------------------------------------------------------------------------

    pub(super) fn stand_in(&self, comp: CompId) -> String {
        self.plan_of(comp)
            .map_or(String::new(), |plan| format!("{}_waiting", plan.name))
    }

    /// Its style: what all views that could be there say about their size.
    pub(super) fn define_stand_in(&self, plan: &Plan<'p>) -> String {
        let mut found = Vec::new();
        self.root_sizes(plan, &plan.frames[0].views, &mut found, 0);
        let mut base = found.first().cloned().unwrap_or_default();
        base.retain(|entry| found.iter().all(|other| other.contains(entry)));
        let style = mosaic_ir::style::Style {
            base,
            rules: Vec::new(),
        };
        self.sheet.define_style(&self.stand_in(plan.id), &style)
    }

    fn root_sizes(&self, plan: &Plan<'p>, views: &[Piece<'p>], found: &mut Vec<Sizes>, depth: u32) {
        for piece in views {
            match piece {
                Piece::Node(node) => found.push(self.sizes_of(node.layer.made.style)),
                Piece::Comp(usage) if depth < 100 => {
                    let from = found.len();
                    if let Some(child) = self.plan_of(usage.usage.comp) {
                        self.root_sizes(child, &child.frames[0].views, found, depth + 1);
                    }
                    let Some(outer) = &usage.outer else { continue };
                    for (prop, value) in self.sizes_of(outer.made.style) {
                        for root in &mut found[from..] {
                            match root.binary_search_by_key(&prop, |(p, _)| *p) {
                                Ok(at) => root[at].1 = value.clone(),
                                Err(at) => root.insert(at, (prop, value.clone())),
                            }
                        }
                    }
                }
                Piece::Choice(choice) => {
                    for branch in &choice.branches {
                        self.root_sizes(plan, &branch.views, found, depth);
                    }
                }
                Piece::For(each) => {
                    self.root_sizes(plan, &plan.frames[each.frame].views, found, depth);
                }
                Piece::Provide(provide) => {
                    self.root_sizes(plan, &provide.views, found, depth);
                }
                Piece::Comp(_) | Piece::Slot(_) => {}
            }
        }
    }

    fn sizes_of(&self, style: mosaic_ir::style::StyleId) -> Sizes {
        use mosaic_ir::style::StyleValue;
        (self.styles.list()[style].base.iter())
            .filter(|(prop, value)| SIZES.contains(prop) && !matches!(value, StyleValue::Slot(_)))
            .cloned()
            .collect()
    }
}

type Sizes = Vec<(mosaic_abi::PropId, mosaic_ir::style::StyleValue)>;
