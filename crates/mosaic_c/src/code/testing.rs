//! Code of `test` blocks: `expect`, and services that are values.

use mosaic_ir::{BinaryOp, Expr, ExprKind, FuncId, Pattern, TyId, intrinsics};

use super::Fun;
use super::args::Want;
use super::call::want;
use super::function::{Made, Shape};
use super::value::{Fx, Own, Val, prec};
use crate::analysis::target;
use crate::context::Cx;
use crate::items::{Item, Needs};

/// What a test does with the program can do anything.
pub(crate) const ANYTHING: Fx = Fx {
    acts: true,
    sees: true,
    changes: true,
    ..super::intrinsic::STOPS
};

impl<'p> Fun<'_, 'p> {
    /// `expect e`
    pub(super) fn expect(&mut self, e: &'p Expr) {
        let at = self.cx.at(e.span);
        match &e.kind {
            // Each side can be wrong for a reason of its own.
            ExprKind::And(a, b) => {
                self.expect(a);
                self.expect(b);
            }
            ExprKind::Binary(op, a, b) if is_comparison(*op) => {
                self.enter();
                let vals = self.operands(&[(a, Want::Lent), (b, Want::Lent)]);
                let mut kept = Vec::new();
                for (val, of) in vals.into_iter().zip([a, b]) {
                    kept.push(self.kept_to_show(val, of.ty));
                }
                let is_true = self.operate(*op, &kept[0], a.ty, &kept[1], b, e);
                let cx = self.cx;
                let [left, right] = [(0, a.ty), (1, b.ty)]
                    .map(|(i, ty)| cx.tell_place(&mut self.needs, ty, &kept[i].text));
                self.expect_alike(&is_true, &left, &right, &at);
                self.leave();
            }
            // `x == none`
            ExprKind::Is(of, pattern) if matches!(**pattern, Pattern::None) => {
                self.enter();
                let val = self.wanted(of, Want::Lent);
                let kept = self.kept_to_show(val, of.ty);
                let is_true = self.has_value(&kept, of.ty, false);
                let left = self.cx.tell_place(&mut self.needs, of.ty, &kept.text);
                self.expect_alike(&is_true, &left, "mos_tell(to, \"none\")", &at);
                self.leave();
            }
            _ => {
                self.enter();
                let val = self.wanted(e, Want::Lent);
                let text = format!("if (!{}) mos_test_wrong({at})", val.at(prec::UNARY));
                self.stmt(&text, val.fx.and(ANYTHING));
                self.leave();
            }
        }
    }

    /// A side of a comparison, which is compared and then shown.
    fn kept_to_show(&mut self, val: Val, ty: TyId) -> Val {
        if val.own == Own::Given {
            self.lent(val, ty)
        } else {
            self.spill(val, ty)
        }
    }

    /// Ends the test if `is_true` is false. `left` and `right` add the text of the two sides to the string `to`.
    fn expect_alike(&mut self, is_true: &Val, left: &str, right: &str, at: &str) {
        self.fx = self.fx.and(is_true.fx).and(ANYTHING);
        self.line(&format!("if (!{}) {{", is_true.at(prec::UNARY)));
        self.line("  mos_str left = MOS_EMPTY, right = MOS_EMPTY, *to = &left;");
        self.line(&format!("  {left};"));
        self.line("  to = &right;");
        self.line(&format!("  {right};"));
        self.line(&format!("  mos_test_differs(left, right, {at});"));
        self.line("}");
    }

    /// Calls a function of a service that is a value, the first of `args`. For an async one, which only starts, `out` is where the result goes.
    pub(crate) fn call_of_value(
        &mut self,
        func: FuncId,
        args: &'p [Expr],
        out: Option<&str>,
    ) -> Option<(String, Fx)> {
        let (of, args) = args.split_first()?;
        let callee = target(self.cx.program, func);
        let params = self.cx.params(callee);
        let mut wants = vec![(of, Want::Lent)];
        wants.extend(args.iter().zip(params).map(|(a, p)| (a, want(*p))));
        let mut vals = self.operands(&wants);
        if self.is_dead {
            return None;
        }
        let of = vals.remove(0);
        let host = self.host;
        let instance = if self.cx.has_instance(callee) {
            let instance = host.instance_of(&mut self.needs, callee)?;
            Some(format!("({} *)(void *){}", instance.ty, of.at(prec::UNARY)))
        } else {
            None
        };
        let fx = self.fx_of(callee).and(ANYTHING);
        let (texts, args_fx) = self.arguments(params, vals, args, fx);
        self.need(Item::Func(callee));
        let out = out.map(str::to_owned);
        let all: Vec<String> = instance.into_iter().chain(texts).chain(out).collect();
        let text = format!("{}({})", self.cx.funcs[callee], all.join(", "));
        Some((text, of.fx.and(args_fx).and(fx)))
    }
}

const fn is_comparison(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge
    )
}

/// A function of `TestClock`, `TestGamepad`, `TestRandom`, `TestHttp`, `TestLocation`, `TestSocket` or `TestSpeech`, whose state the library keeps for each instance.
pub(super) fn service_function(
    cx: &Cx,
    shape: &Shape,
    mut needs: Needs,
    func: FuncId,
    name: &str,
) -> Made {
    let f = &cx.program.funcs[func];
    let head = shape.head(cx, &mut needs);
    let of = "&self->inst";
    let names = shape.names().1;
    let at = cx.at(f.span);
    let mut start = |call: &str| {
        let base = cx.layouts.base(f.ret);
        needs.add(Item::Operation(base));
        let unused = if cx.is_unit(f.ret) {
            ""
        } else {
            "  MOS_UNUSED(out);\n"
        };
        format!(
            "{unused}  mos_task *op = mos_op_new(&{});\n  {call};\n  return op;\n",
            cx.operation_kind(base)
        )
    };
    let body = match &*intrinsics::normalized(name) {
        "testclock.now" => {
            let ty = cx.ty(&mut needs, f.ret);
            format!("  return ({ty}){{mos_test_clock_now({of})}};\n")
        }
        "testclock.pass" => format!("  mos_test_clock_advance({of}, {}, {at});\n", names[0]),
        "testclock.leap" => format!("  mos_test_clock_skip({of}, {}, {at});\n", names[0]),
        "testclock.sleep" => start(&format!("mos_test_clock_sleep(op, {of}, {})", names[0])),
        "testclock.frame" => start(&format!("mos_test_clock_frame(op, {of})")),
        "testgamepad.settle"
        | "testhttp.settle"
        | "testlocation.settle"
        | "testsocket.settle"
        | "testspeech.settle" => "  MOS_UNUSED(self);\n  mos_test_follow();\n".to_owned(),
        "testnotifications.lead" => {
            format!("  MOS_UNUSED(self);\n  mos_test_lead({});\n", names[0])
        }
        "testrandom.float" => format!("  return mos_test_random({of});\n"),
        _ => return Made::default(),
    };
    let start = if shape.is_public { "" } else { "static " };
    Made {
        text: format!("{start}{head} {{\n{body}}}\n"),
        needs,
        problems: Vec::new(),
    }
}
