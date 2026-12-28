//! Views as values: blocks between the braces of a component, and components that functions give.

use std::fmt::Write;

use mosaic_ir::{BlockId, CellId, CompId, CompUse, Expr, Ty, TyId, TypeTable};

use super::frame::Writer;
use super::plan::{Frame, Plan, Source};
use super::site::Site;
use super::text::not;
use super::{Views, declared};
use crate::code::Fun;
use crate::code::args::Want;
use crate::code::value::{Fx, Val};
use crate::file::Pieces;
use crate::items::{Item, Needs, Op};
use crate::names;

/// The parameters of every function that shows a view value.
const SHOW: &str = "void *of, mos_frame *up, uint32_t pos, mos_node parent, mos_node before";

impl<'c, 'p> Views<'c, 'p> {
    /// A block as a value. With parameters it is a function.
    pub(super) fn view_block(
        &self,
        site: &Site<'_, 'c, 'p>,
        fun: &mut Fun<'_, '_>,
        block: BlockId,
        ty: TyId,
    ) -> Option<Val> {
        let plan = site.plan;
        let is_view = self.cx.layouts.base(ty) == TypeTable::VIEW;
        if is_view && super::reads::is_empty(&plan.comp.blocks[block]) {
            return Some(Val::given("MOS_NO_VIEW", Fx::NONE));
        }
        let at = plan.frame_with(block);
        let frame = &plan.frames[at];
        let outer = &plan.frames[frame.up];
        fun.need(Item::Shown(plan.id, at as u32));
        fun.need(Item::Frame(plan.id, at as u32));
        if is_view {
            return Some(Val::given(shown_of(frame, outer), Fx::NONE));
        }
        if self.block_params(plan, frame).is_empty() {
            fun.need(Item::Lazy(plan.id, at as u32));
        }
        Some(Val::given(
            format!("{}_function({})", frame.name, outer.var()),
            Fx::NONE,
        ))
    }

    /// The view that a block with parameters is for these values.
    pub(super) fn view_with<'q>(
        &self,
        site: &Site<'_, 'c, 'p>,
        fun: &mut Fun<'_, 'q>,
        block: BlockId,
        args: &'q [Expr],
    ) -> Option<Val> {
        let plan = site.plan;
        let at = plan.frame_with(block);
        let frame = &plan.frames[at];
        fun.need(Item::Shown(plan.id, at as u32));
        fun.need(Item::Frame(plan.id, at as u32));
        if args.is_empty() {
            return Some(Val::given(
                shown_of(frame, &plan.frames[frame.up]),
                Fx::NONE,
            ));
        }
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Own)).collect();
        let vals = fun.operands(&wants);
        let mut all = vec![plan.frames[frame.up].var().to_owned()];
        let mut fx = Fx::NONE;
        for val in vals {
            fx = fx.and(val.fx);
            all.push(val.text);
        }
        Some(Val::given(
            format!("{}_of({})", frame.name, all.join(", ")),
            fx,
        ))
    }

    /// The type of the function that a block with parameters is.
    fn block_ty(&self, plan: &Plan<'p>, params: &[CellId]) -> Option<TyId> {
        let types = &self.cx.program.types;
        let wanted: Vec<TyId> = params.iter().map(|p| plan.comp.cells[*p].ty).collect();
        let is_it = |ty: &Ty| {
            matches!(ty, Ty::Func { is_async: false, params, ret }
                if *ret == TypeTable::VIEW && *params == wanted)
        };
        types.iter().find(|(_, ty)| is_it(ty)).map(|(id, _)| id)
    }

    /// The names that code needs to give a block away.
    pub(super) fn define_shown_name(&self, out: &mut Pieces, comp: CompId, at: u32) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let frame = &plan.frames[at as usize];
        let name = &frame.name;
        let params = self.block_params(plan, frame);
        let mut needs = Needs::default();
        needs.add(Item::Inst(comp));
        let mut text = format!("static mos_frame *{name}_make({SHOW});\n");
        if params.is_empty() {
            _ = writeln!(
                text,
                "static const mos_view_kind {name}_view = {{mos_view_free, {name}_make, mos_view_same, mos_frame_visit}};"
            );
            out.need_all(self.cx, &needs);
            out.push(&text);
            return;
        }
        _ = writeln!(text, "static void {name}_free(void *of);");
        let visit = if self.cx.circles.has_comp(comp) {
            _ = writeln!(
                text,
                "static void {name}_visit_value(const void *of, mos_visitor *v);"
            );
            format!("{name}_visit_value")
        } else {
            "NULL".to_owned()
        };
        _ = writeln!(
            text,
            "static bool {name}_change(mos_frame *shown, void *of);"
        );
        _ = writeln!(
            text,
            "static const mos_view_kind {name}_view = {{{name}_free, {name}_make, {name}_change, {visit}}};"
        );
        text.push_str(&self.block_functions(&mut needs, plan, frame, &params));
        out.need_all(self.cx, &needs);
        out.push(&text);
    }

    /// For a block without parameters that is given away as a function.
    pub(super) fn define_lazy(&self, out: &mut Pieces, comp: CompId, at: u32) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let frame = &plan.frames[at as usize];
        let mut needs = Needs::default();
        needs.add(Item::Shown(comp, at));
        needs.add(Item::Frame(comp, at));
        let text = self.block_function(&mut needs, plan, frame, &[]);
        out.need_all(self.cx, &needs);
        out.push_function(&text);
    }

    /// For a block with parameters: the function that makes a view of it with values, and the function value that calls this one.
    fn block_functions(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        frame: &Frame<'p>,
        params: &[CellId],
    ) -> String {
        let cx = self.cx;
        let name = &frame.name;
        let outer = &plan.frames[frame.up];
        let keep = format!("mos_frame_keep({})", outer.as_frame());
        let own = format!("{} *{}", outer.name, outer.var());
        let mut heads = vec![own];
        let mut given = vec!["1".to_owned(), keep];
        for (i, cell) in params.iter().enumerate() {
            let ty = plan.comp.cells[*cell].ty;
            let c_type = cx.ty(needs, ty).to_owned();
            heads.push(declared(&c_type, &format!("a{i}")));
            given.push(format!("a{i}"));
        }
        let text = format!(
            "MOS_LOCAL mos_view {name}_of({}) {{\n  {name}_value *v = mos_alloc(sizeof *v);\n  *v = ({name}_value){{{}}};\n  return (mos_view){{&{name}_view, v}};\n}}\n",
            heads.join(", "),
            given.join(", ")
        );
        text + &self.block_function(needs, plan, frame, params)
    }

    /// The function value that gives the view of a block. Nothing when no type in the program is one of such functions.
    fn block_function(
        &self,
        needs: &mut Needs,
        plan: &Plan<'p>,
        frame: &Frame<'p>,
        params: &[CellId],
    ) -> String {
        let cx = self.cx;
        let Some(ty) = self.block_ty(plan, params) else {
            return String::new();
        };
        let name = &frame.name;
        let outer = &plan.frames[frame.up];
        let keep = format!("mos_frame_keep({})", outer.as_frame());
        let own = format!("{} *{}", outer.name, outer.var());
        let fn_ty = cx.ty(needs, ty).trim_end().to_owned();
        let var = outer.var();
        let mut lent = vec![format!("const struct {fn_ty}_data *fn")];
        let mut copies = vec![format!("((const {name}_data *)fn)->{var}")];
        for (i, cell) in params.iter().enumerate() {
            let ty = plan.comp.cells[*cell].ty;
            lent.push(format!("{}a{i}", cx.param_ty(needs, ty)));
            let place = if cx.layouts.get(ty).by_pointer() {
                format!("*a{i}")
            } else {
                format!("a{i}")
            };
            copies.push(cx.copy(needs, ty, &place));
        }
        let shown = if params.is_empty() {
            format!(
                "{} *{var} = {};\n  return {}",
                outer.name,
                copies[0],
                shown_of(frame, outer)
            )
        } else {
            format!("return {name}_of({})", copies.join(", "))
        };
        let (visit, visit_name) = if cx.circles.has_comp(plan.id) {
            let text = format!(
                "static void {name}_visit_fn(const void *fn, mos_visitor *v) {{ mos_see(v, &((const {name}_data *)fn)->{var}->{}, mos_frame_visit); }}\n",
                outer.header()
            );
            (text, format!("{name}_visit_fn"))
        } else {
            (String::new(), "NULL".to_owned())
        };
        let mark = if cx.apart.is_empty() {
            ""
        } else {
            " MOS_FN_MARK(NULL)"
        };
        format!(
            "typedef struct {name}_data {{\n  struct {fn_ty}_data fn;\n  {own};\n}} {name}_data;
static mos_view {name}_call({}) {{
  {shown};
}}
static void {name}_drop_fn(void *fn) {{ mos_frame_drop(&(({name}_data *)fn)->{var}->{}); }}
{visit}static const mos_fn_kind {name}_fn = {{sizeof({name}_data), {name}_drop_fn, {visit_name}{mark}}};
MOS_LOCAL {fn_ty} {name}_function({own}) {{
  {name}_data t = {{{{MOS_FN_OWNED(&{name}_fn), {name}_call}}, {keep}}};
  return ({fn_ty})mos_fn_new(&t.fn.head);
}}
",
            lent.join(", "),
            outer.header(),
        )
    }

    /// A component as a value, with its properties.
    pub(super) fn make_view<'q>(&self, fun: &mut Fun<'_, 'q>, usage: &'q CompUse) -> Option<Val> {
        let child = self.plan_of(usage.comp)?;
        fun.need(Item::Made(usage.comp));
        let wants: Vec<_> = (usage.props.iter())
            .map(|(_, code)| (&code.expr, Want::Own))
            .collect();
        let vals = fun.operands(&wants);
        let fx = vals.iter().fold(Fx::NONE, |fx, v| fx.and(v.fx));
        let mut t = super::text::Text::new(self);
        let args = child.arguments(self, &mut t, |cell| {
            let at = usage.props.iter().position(|(c, _)| *c == cell)?;
            vals.get(at).map(|v| v.text.clone())
        });
        fun.needs.extend(&t.needs);
        // Defaults that aren't constants are properties that the component computes itself.
        Some(Val::given(
            format!("{}_as_view({})", child.name, args.join(", ")),
            fx,
        ))
    }

    /// `mos_view Card_as_view(mos_str title)`
    pub(super) fn made_head(&self, needs: &mut Needs, plan: &Plan<'p>) -> String {
        let mut params = Vec::new();
        if plan.has_given() {
            params.push("uint32_t given".to_owned());
        }
        for prop in &plan.comp.props {
            let of = &plan.comp.cells[prop.cell];
            let c_type = self.cx.ty(needs, of.ty).to_owned();
            params.push(declared(&c_type, &names::property(of.name.as_str())));
        }
        let params = if params.is_empty() {
            "void".to_owned()
        } else {
            params.join(", ")
        };
        format!("mos_view {}_as_view({params})", plan.name)
    }

    /// How a component is shown as a value: a block with its properties, from which instances are made.
    pub(super) fn define_made(&self, out: &mut Pieces, comp: CompId) {
        let Some(plan) = self.plan_of(comp) else {
            return;
        };
        let cx = self.cx;
        let name = &plan.name;
        let mut needs = Needs::default();
        needs.add(Item::Frame(comp, 0));
        let head = self.made_head(&mut needs, plan);
        let mut lines = String::from("  uint32_t owners;\n");
        let mut given = vec!["1".to_owned()];
        let mut args = vec!["up, pos, parent, before".to_owned()];
        if !plan.events.is_empty() {
            args.push("NULL".into());
        }
        if plan.is_dressed {
            args.push("NULL".into());
        }
        if !plan.events.is_empty() || plan.is_dressed {
            args.push("NULL".into());
        }
        if plan.has_given() {
            lines.push_str("  uint32_t given;\n");
            given.push("given".into());
            args.push("v->given".into());
        }
        let (mut drops, mut sets, mut sees) = (String::new(), String::new(), String::new());
        for prop in &plan.comp.props {
            let of = &plan.comp.cells[prop.cell];
            let c_type = cx.ty(&mut needs, of.ty).to_owned();
            let field = names::property(of.name.as_str());
            _ = writeln!(lines, "  {};", declared(&c_type, &format!("prop_{field}")));
            given.push(field.clone());
            let place = format!("v->prop_{field}");
            // What isn't given has no value that could be copied.
            let bit = plan.given(prop.cell);
            let copy = cx.copy(&mut needs, of.ty, &place);
            args.push(match bit {
                Some(bit) if cx.layouts.get(of.ty).counted => {
                    let zero = self.zero(&mut needs, of.ty);
                    format!("v->given & {bit} ? {copy} : {zero}")
                }
                _ => copy.clone(),
            });
            if let Some(drop) = cx.drop(&mut needs, of.ty, &place) {
                let test = bit.map_or(String::new(), |bit| format!("if (v->given & {bit}) "));
                _ = writeln!(drops, "  {test}{drop};");
            }
            if let Some(see) = cx.see(&mut needs, of.ty, &format!("x->prop_{field}")) {
                let test = bit.map_or(String::new(), |bit| format!("if (x->given & {bit}) "));
                _ = writeln!(sees, "  {test}{see};");
            }
            needs.add(Item::Setter(comp, prop.cell));
            let set = &plan.cells[prop.cell].set;
            let test = bit.map_or(String::new(), |bit| format!("if (v->given & {bit}) "));
            _ = writeln!(sets, "  {test}{set}(self, {copy});");
        }
        let used = |body: &str, line: &str| {
            if body.is_empty() {
                String::new()
            } else {
                line.to_owned()
            }
        };
        let cast = format!("  {name}_value *v = of;\n");
        let of_unused = "  MOS_UNUSED(of);\n";
        let mut change = String::new();
        if plan.has_given() {
            _ = writeln!(change, "  if (self->given != v->given) return false;");
        }
        change.push_str(&sets);
        let change_start = if change.is_empty() {
            of_unused.to_owned()
        } else {
            format!("{cast}  {name} *self = ({name} *)shown;\n")
        };
        let has_props = args.len() > 1 && args.iter().any(|a| a.contains("v->"));
        let visit = if sees.is_empty() {
            "NULL".to_owned()
        } else {
            sees = format!(
                "static void {name}_value_visit(const void *of, mos_visitor *v) {{\n  const {name}_value *x = of;\n{sees}}}\n"
            );
            format!("{name}_value_visit")
        };
        let text = format!(
            "typedef struct {name}_value {{
{lines}}} {name}_value;
{sees}static void {name}_value_free(void *of) {{
{}{drops}  mos_free(of, sizeof({name}_value));
}}
static mos_frame *{name}_value_show({SHOW}) {{
{}  return &{}({})->inst.frame;
}}
static bool {name}_value_change(mos_frame *shown, void *of) {{
{change_start}{change}  mos_frame_update(shown);
  return true;
}}
static const mos_view_kind {name}_value_kind = {{{name}_value_free, {name}_value_show, {name}_value_change, {visit}}};
static {head} {{
  {name}_value *v = mos_alloc(sizeof *v);
  *v = ({name}_value){{{}}};
  return (mos_view){{&{name}_value_kind, v}};
}}
",
            used(&drops, &cast),
            if has_props { cast.as_str() } else { of_unused },
            plan.new,
            args.join(", "),
            given.join(", "),
        );
        out.need_all(cx, &needs);
        out.push_function(&text);
    }
}

/// The view that a block without parameters is.
fn shown_of(frame: &Frame<'_>, outer: &Frame<'_>) -> String {
    format!(
        "(mos_view){{&{}_view, mos_frame_keep({})}}",
        frame.name,
        outer.as_frame()
    )
}

impl Writer<'_, '_, '_> {
    /// For a block with parameters: how its values end, and what happens when a frame that shows it gets others.
    pub(super) fn value_functions(&mut self, params: &[CellId]) {
        let (views, plan, cx) = (self.views, self.plan, self.views.cx);
        let frame = self.frame();
        let name = &frame.name;
        let (var, outer) = (frame.var(), &plan.frames[frame.up]);
        let (mut drops, mut sets, mut sees) = (String::new(), String::new(), String::new());
        for cell in params {
            let ty = plan.comp.cells[*cell].ty;
            let field = &plan.cells[*cell].field;
            let place = format!("v->{field}");
            if let Some(drop) = cx.drop(&mut self.needs, ty, &place) {
                _ = writeln!(drops, "  {drop};");
            }
            if let Some(see) = cx.see(&mut self.needs, ty, &format!("x->{field}")) {
                _ = writeln!(sees, "  {see};");
            }
            let own = format!("{var}->{field}");
            let same = cx.op(&mut self.needs, Op::Same, ty, &own, &place);
            let copy = cx.copy(&mut self.needs, ty, &place);
            let set = cx.set(&mut self.needs, ty, &own, &copy);
            let source = Source::Cell(*cell);
            let bits = plan.dirty_of(source);
            let mut body = format!("    {set};\n");
            if bits != 0 {
                _ = writeln!(body, "    shown->dirty |= {};", plan.bit_names(bits));
            }
            let stales = plan.stales(source);
            if stales != 0 {
                _ = writeln!(
                    body,
                    "    v->self->inst.frame.stale |= {};",
                    plan.bit_names(stales)
                );
            }
            _ = writeln!(sets, "  if ({}) {{\n{body}  }}", not(&same));
        }
        _ = views;
        if cx.circles.has_comp(plan.id) {
            self.before.push_str(&format!(
                "static void {name}_visit_value(const void *of, mos_visitor *v) {{
  const {name}_value *x = of;
{sees}  mos_see(v, &x->self->{}, mos_frame_visit);
}}
",
                outer.header()
            ));
        }
        self.before.push_str(&format!(
            "static void {name}_free(void *of) {{
  {name}_value *v = of;
{drops}  mos_frame_drop(&v->self->{});
  mos_free(v, sizeof *v);
}}
static bool {name}_change(mos_frame *shown, void *of) {{
  {name} *{var} = ({name} *)shown;
  {name}_value *v = of;
  if ({var}->shown.block.self != v->self) return false;
  mos_view old = {var}->shown.view;
  {var}->shown.view = mos_view_keep((mos_view){{old.kind, of}});
  mos_view_drop(old);
{sets}  mos_frame_update(shown);
  return true;
}}
",
            outer.header()
        ));
    }
}
