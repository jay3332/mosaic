//! Kernels for many values at once: a loop over the reference, and versions on lanes that are chosen by what the processor can do.

use std::fmt::Write;

use mosaic_ir::{Expr, ExprKind, FuncBody, FuncId, KernelId, Optimize, TyId};

use super::Fun;
use super::args::Want;
use super::intrinsic::STOPS;
use super::value::{Fx, Own, Val};
use crate::context::{Cx, Param};
use crate::file::Pieces;
use crate::items::{Item, Needs};
use crate::target::Arch;
use crate::types::layout::{Repr, lane_suffix};

/// The versions of a kernel that a program for one target has.
struct Versions {
    /// For one set of values.
    one: FuncId,
    /// On 16 lanes, for every processor of the target.
    lanes: Option<FuncId>,
    /// On 32 lanes, for those with AVX2.
    wide: Option<FuncId>,
}

impl Cx<'_> {
    /// Whether a function has values on lanes in it. Such functions are written once for each number of lanes.
    pub fn has_lanes(&self, func: FuncId) -> bool {
        self.program.funcs[func]
            .locals
            .iter()
            .any(|l| matches!(self.layouts.get(l.ty).repr, Repr::Lanes(_)))
            || matches!(
                self.layouts.get(self.program.funcs[func].ret).repr,
                Repr::Lanes(_)
            )
    }

    /// The text of a function on 16 lanes for 32.
    pub(crate) fn wider(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len() + 64);
        let mut rest = text;
        while let Some(start) = rest.find(|c: char| c.is_ascii_alphabetic() || c == '_') {
            out.push_str(&rest[..start]);
            rest = &rest[start..];
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let word = &rest[..end];
            if let Some(name) = word.strip_prefix("mos_lanes16_") {
                _ = write!(out, "mos_lanes32_{name}");
            } else if word == "MOS_LANES" {
                out.push_str("MOS_WIDE");
            } else {
                out.push_str(word);
                if self.lane_names.contains(word) {
                    out.push_str("_wide");
                }
            }
            rest = &rest[end..];
        }
        out + rest
    }

    fn versions(&self, kernel: KernelId) -> Versions {
        let kernel = &self.program.kernels[kernel];
        let find = |names: &[&str]| {
            let is_wanted = |func: &FuncId| !self.options.without.contains(func);
            names
                .iter()
                .find_map(|name| {
                    kernel
                        .impls
                        .iter()
                        .find(|(of, func)| of.as_str() == *name && is_wanted(func))
                })
                .map(|(_, func)| *func)
        };
        let is_x64 = self.options.target.arch == Arch::X64;
        let lanes = match self.options.target.arch {
            Arch::X64 => find(&["simd"]),
            Arch::Arm64 => find(&["neon", "simd"]),
            Arch::Wasm32 => find(&["wasm_simd", "simd"]),
            Arch::Arm | Arch::Riscv64 => None,
        };
        let one = find(&["portable"])
            .filter(|f| !self.analysis.stops[*f])
            .unwrap_or(kernel.reference);
        let wide = if is_x64 && self.options.optimize != Optimize::Size {
            find(&["avx2", "simd"])
        } else {
            None
        };
        Versions { one, lanes, wide }
    }

    fn over_name(&self, kernel: KernelId, lists: u32) -> String {
        let kernel = &self.program.kernels[kernel];
        let count = self.program.funcs[kernel.func].params;
        let name = &self.funcs[kernel.func];
        if lists == (1u32 << count) - 1 {
            format!("{name}_over")
        } else {
            format!("{name}_over_{lists}")
        }
    }

    /// Makes `fade_over`, which runs a kernel for each set of items of lists.
    pub(crate) fn define_kernel(&self, out: &mut Pieces, id: KernelId, lists: u32) {
        let kernel = &self.program.kernels[id];
        let func = &self.program.funcs[kernel.func];
        let name = self.over_name(id, lists);
        let versions = self.versions(id);
        let types: Vec<TyId> = (0..func.params)
            .map(|p| func.locals[mosaic_ir::LocalId(p)].ty)
            .collect();
        let is_list = |p: usize| lists >> p & 1 == 1;
        let mut needs = Needs::default();
        let ret = self.ty(&mut needs, func.ret).to_owned();
        let c_types: Vec<String> = types
            .iter()
            .map(|ty| self.ty(&mut needs, *ty).to_owned())
            .collect();
        // What each version gets: pointers to the items, single values, and the count.
        let params: Vec<String> = (0..types.len())
            .map(|p| match is_list(p) {
                true => format!("const {} *x{p}", c_types[p]),
                false => format!("{}x{p}", self.param_ty(&mut needs, types[p])),
            })
            .collect();
        let params = format!("{ret} *out, {}, uint32_t count", params.join(", "));
        let mut text = String::new();
        self.write_plain_loop(
            &mut needs,
            &mut text,
            versions.one,
            &name,
            &params,
            &types,
            lists,
        );
        let mut start = String::new();
        let is_apart = self.runs_apart(kernel.func, func.ret, &types);
        let in_c = |ty: TyId| self.layouts.name(ty).to_owned();
        let card = self.on_card(id, lists, &name, &types, &params, &in_c);
        let args = (0..types.len())
            .map(|p| match (is_apart, is_list(p)) {
                (true, true) => format!("r->x{p} + from"),
                (true, false) => format!("r->x{p}"),
                (false, true) => format!("x{p}->at"),
                (false, false) => format!("x{p}"),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let out_at = if is_apart { "r->out + from" } else { "out->at" };
        let args = format!("({out_at}, {args}, count)");
        let leave = match (is_apart, &card) {
            (true, _) => "return",
            (false, None) => "return out",
            // Something follows.
            (false, Some(_)) => "break",
        };
        if let Some(wide) = versions.wide {
            needs.add(Item::Wide(wide));
            let loop_text = self.lane_loop(wide, &name, &params, &types, func.ret, lists);
            _ = write!(
                text,
                "#if defined(MOS_WIDE)\n{}#endif\n",
                self.wider(&loop_text)
                    .replace(&format!("{name}_lanes("), &format!("{name}_lanes_wide("))
            );
            _ = write!(
                start,
                "#if defined(MOS_WIDE)\n  if (mos_has_avx2()) {{\n    {name}_lanes_wide{args};\n    {leave};\n  }}\n#endif\n"
            );
        }
        match versions.lanes {
            Some(lanes) => {
                needs.add(Item::Func(lanes));
                text.push_str(&self.lane_loop(lanes, &name, &params, &types, func.ret, lists));
                _ = writeln!(start, "  {name}_lanes{args};");
            }
            None => _ = writeln!(start, "  {name}_each{args};"),
        }
        if versions.lanes.is_some() {
            // The compiler leaves it out when nothing calls it.
            text = text.replacen("static void", "MOS_LOCAL void", 1);
        }
        if is_apart {
            let fields = (0..types.len()).map(|p| match is_list(p) {
                true => format!("const {} *x{p}", c_types[p]),
                false => format!("{}x{p}", self.param_ty(&mut needs, types[p])),
            });
            let fields = fields.collect::<Vec<_>>().join("; ");
            _ = write!(
                text,
                "typedef struct {name}_all {{ {ret} *out; {fields}; }} {name}_all;\n\
                 static void {name}_part(const void *cx, uint32_t from, uint32_t count) {{\n  \
                 const {name}_all *r = (const {name}_all *)cx;\n{start}}}\n\
                 static mos_pieces {name}_pieces;\n"
            );
            let values = (0..types.len()).map(|p| match is_list(p) {
                true => format!("x{p}->at"),
                false => format!("x{p}"),
            });
            let values = values.collect::<Vec<_>>().join(", ");
            start = format!(
                "  {name}_all all = {{out->at, {values}}};\n  mos_run_apart(&{name}_pieces, {name}_part, &all, count);\n"
            );
        }
        if let Some(card) = card {
            text += &card.text;
            if leave == "break" && start.contains("break;") {
                start = format!("  do {{\n{start}  }} while (0);\n");
            }
            start = card.first + &start + &card.last;
        }
        let result = self.list_of(func.ret);
        let result = self.ty(&mut needs, result).to_owned();
        let mut heads = Vec::new();
        for (p, ty) in types.iter().enumerate() {
            heads.push(match is_list(p) {
                true => format!("{} x{p}", {
                    let list = self.list_of(*ty);
                    self.ty(&mut needs, list).to_owned()
                }),
                false => format!("{}x{p}", self.param_ty(&mut needs, *ty)),
            });
        }
        let first = lists.trailing_zeros();
        _ = write!(
            text,
            "static {result} {name}({}, mos_at at) {{\n  uint32_t count = x{first}->head.count;\n",
            heads.join(", ")
        );
        for p in (first as usize + 1..types.len()).filter(|p| is_list(*p)) {
            _ = writeln!(
                text,
                "  if (MOS_UNLIKELY(x{p}->head.count != count)) mos_stop_counts(count, x{p}->head.count, at);"
            );
        }
        if lists.count_ones() == 1 && !start.contains(", at)") {
            text.push_str("  MOS_UNUSED(at);\n");
        }
        // Empty lists are all the same one, which isn't written to.
        _ = write!(
            text,
            "  {result} out = {result}_new(count);\n  if (count == 0) return out;\n  out->head.count = count;\n{start}  return out;\n}}\n"
        );
        out.need_all(self, &needs);
        out.push_function(&text);
    }

    /// Whether several threads can do the loop together, if a work runs the kernel.
    fn runs_apart(&self, kernel: FuncId, ret: TyId, params: &[TyId]) -> bool {
        self.in_works.contains(&kernel)
            && (params.iter().chain([&ret])).all(|ty| !self.layouts.get(*ty).counted)
    }

    /// The loop over a function for one set of values.
    #[expect(
        clippy::too_many_arguments,
        reason = "all of it is decided in one place"
    )]
    fn write_plain_loop(
        &self,
        needs: &mut Needs,
        text: &mut String,
        one: FuncId,
        name: &str,
        params: &str,
        types: &[TyId],
        lists: u32,
    ) {
        needs.add(Item::Func(one));
        let mut args = Vec::new();
        for (p, ty) in types.iter().enumerate() {
            let layout = self.layouts.get(*ty);
            let is_list = lists >> p & 1 == 1;
            let place = match (is_list, layout.by_pointer()) {
                (true, _) => format!("x{p}[i]"),
                (false, true) => format!("*x{p}"),
                (false, false) => format!("x{p}"),
            };
            args.push(match self.params(one)[p] {
                Param::Given => self.copy(needs, *ty, &place),
                Param::Part => format!("{place}->at, {place}->head.count"),
                _ if layout.by_pointer() => crate::types::owners::address(&place),
                _ => place,
            });
        }
        _ = write!(
            text,
            "static void {name}_each({params}) {{\n  for (uint32_t i = 0; i < count; i++) out[i] = {}({});\n}}\n",
            self.funcs[one],
            args.join(", ")
        );
    }

    /// The loop over a function on lanes. What is left at the end is copied to a place that has room for all lanes.
    fn lane_loop(
        &self,
        lanes: FuncId,
        name: &str,
        params: &str,
        types: &[TyId],
        ret: TyId,
        lists: u32,
    ) -> String {
        let suffix = |ty: TyId| lane_suffix(&self.layouts.get(ty).repr);
        let is_list = |p: usize| lists >> p & 1 == 1;
        let mut text =
            format!("MOS_LANES_LOOP void {name}_lanes({params}) {{\n  uint32_t i = 0;\n");
        for (p, ty) in types.iter().enumerate().filter(|(p, _)| !is_list(*p)) {
            _ = writeln!(
                text,
                "  mos_lanes16_{0} all{p} = mos_lanes16_all_{0}(x{p});",
                suffix(*ty)
            );
        }
        let args = |at: &dyn Fn(usize) -> String| {
            let each = types.iter().enumerate().map(|(p, ty)| {
                if is_list(p) {
                    format!("mos_lanes16_load_{}({})", suffix(*ty), at(p))
                } else {
                    format!("all{p}")
                }
            });
            each.collect::<Vec<_>>().join(", ")
        };
        let (r, call) = (suffix(ret), &self.funcs[lanes]);
        _ = writeln!(
            text,
            "  for (; count - i >= mos_lanes16_count; i += mos_lanes16_count) mos_lanes16_store_{r}(out + i, {call}({}));",
            args(&|p| format!("x{p} + i"))
        );
        text.push_str("  if (i == count) return;\n  size_t left = count - i;\n");
        for (p, ty) in types.iter().enumerate().filter(|(p, _)| is_list(*p)) {
            let c_type = self.layouts.name(*ty);
            _ = writeln!(
                text,
                "  {c_type} rest{p}[mos_lanes16_count] = {{0}};\n  memcpy(rest{p}, x{p} + i, left * sizeof(rest{p}[0]));"
            );
        }
        _ = writeln!(
            text,
            "  {} rest[mos_lanes16_count];\n  mos_lanes16_store_{r}(rest, {call}({}));\n  memcpy(out + i, rest, left * sizeof(rest[0]));\n}}",
            self.layouts.name(ret),
            args(&|p| format!("rest{p}"))
        );
        text
    }

    /// The type of lists of a type. Lists of `Weight` and of `int` are different types in C, so a list of just this type
    /// comes first, and then one of a type that is stored in the same way.
    fn list_of(&self, item: TyId) -> TyId {
        let find = |is_it: &dyn Fn(TyId) -> bool| {
            let mut ids = self.program.types.iter().map(|(id, _)| id);
            ids.find(|id| matches!(self.layouts.get(*id).repr, Repr::List(of) if is_it(of)))
        };
        let base = self.layouts.base(item);
        find(&|of| of == item)
            .or_else(|| find(&|of| self.layouts.base(of) == base))
            .map_or(item, |id| self.layouts.base(id))
    }
}

impl<'p> Fun<'_, 'p> {
    /// `fade.over(old, new, 128)`
    pub(crate) fn over(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let kernel = match args.first().map(|a| &a.kind) {
            Some(ExprKind::Closure(func, _)) => match self.cx.program.funcs[*func].body {
                FuncBody::Kernel(kernel) => Some(kernel),
                _ => None,
            },
            _ => None,
        };
        let Some(id) = kernel else {
            self.problem(e.span, "`over` needs the name of a kernel");
            return Val::constant("0", Own::Plain);
        };
        let kernel = &self.cx.program.funcs[self.cx.program.kernels[id].func];
        let args = &args[1..];
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Pass)).collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return Val::constant("0", Own::Plain);
        }
        let mut lists = 0;
        for (p, arg) in args.iter().enumerate() {
            if self.cx.layouts.base(arg.ty)
                != self
                    .cx
                    .layouts
                    .base(kernel.locals[mosaic_ir::LocalId(p as u32)].ty)
            {
                lists |= 1 << p;
            }
        }
        self.need(Item::Kernel(id, lists));
        let mut texts: Vec<String> = vals
            .iter()
            .zip(args)
            .map(|(v, a)| self.passed(v, a.ty))
            .collect();
        texts.push(self.cx.at(e.span));
        let fx = vals.iter().fold(Fx::NONE, |fx, v| fx.and(v.fx)).and(STOPS);
        let name = self.cx.over_name(id, lists);
        self.called(format!("{name}({})", texts.join(", ")), e.ty, fx)
    }
}
