//! What is carried to another place: `carry` and `grip`, the views that take it, and the lists that have places for it. All else is in the runtime's `carry.js`.

use mosaic_abi::PropId;
use mosaic_base::Span;
use mosaic_ir::carry::Carries;
use mosaic_ir::style::{Layer, Style};
use mosaic_ir::{Attr, BlockId, Handler};

use super::attrs::{Found, Host};
use super::events::Listener;
use crate::code::Gen;
use crate::js::{self, Stmt, Var};

impl<'p> Gen<'p> {
    /// `carry` and `grip` of a view, or of a call that has it as its root.
    pub(super) fn carried(
        &mut self,
        attrs: &'p [Attr],
        style: &Style,
        layer: &Layer<'p>,
        host: &Host,
    ) {
        let picks = js::Expr::int(host.element.picks.into());
        if let Some(attr) = attrs.iter().find(|attr| attr.prop == PropId::Carry) {
            self.hear_carrying();
            let n = self.node_var(&host.outer);
            let ty = self.program.carried(attr.value.expr.ty);
            let motion = self.usual_motion("_carry");
            let args = vec![n, js::Expr::int(ty.into()), picks.clone(), motion];
            let set = self.call("carries", args, attr.value.expr.span);
            let set = self.made("carry", set);
            let bits = self.bits_of(&attr.value);
            let (stmts, value) = self.apart(|g| g.seen(&attr.value));
            self.set_when_new(stmts, value, bits, None, |value| {
                js::Expr::call(set.into(), vec![value], Span::default())
            });
        }
        let found = self.found(style, layer, PropId::Grip);
        let Some(found) =
            found.filter(|found| !matches!(found, Found::Constant(js::Expr::Bool(false))))
        else {
            return;
        };
        self.hear_carrying();
        let n = self.node_var(&host.outer);
        let set = self.of_runtime("setGrip");
        let (stmts, value, bits) = found.parts();
        self.set_when_new(stmts, value, bits, None, |value| {
            js::Expr::call(set, vec![n, value, picks], Span::default())
        });
    }

    fn hear_carrying(&mut self) {
        use Listener as L;
        for listener in [
            L::Click,
            L::ContextMenu,
            L::Pointer,
            L::PointerDown,
            L::Key,
            L::MouseDown,
            L::Carry,
        ] {
            self.hears(listener);
        }
    }

    /// A handler for `drop` of something that a view of the program carries.
    pub(super) fn take_carried(&mut self, handler: &'p Handler, n: js::Expr) {
        let (what, before) = self.program.numbers(handler.func);
        let numbers = [what, before].map(|number| js::Expr::int(number.into()));
        let mut args = vec![n];
        args.extend(numbers);
        args.push(self.plain_handler(handler.func).into());
        if self.program.takes(handler.func).is_asked {
            args.push(js::Expr::Bool(true));
        }
        let call = self.call("takes", args, handler.span);
        self.once(vec![Stmt::expr(call)]);
    }

    /// Tells the runtime of a `for` whose items can have places between them.
    pub(super) fn note_items(&mut self, r: Var, body: BlockId) {
        let comp = self.current_comp();
        let plan = self.plan();
        let sure = plan.dropped.iter().filter_map(|&(what, before)| {
            let carries = self.program.carries(comp, body, what, before);
            let is_sure = js::Expr::Bool(carries == Carries::Yes);
            let [what, before] = [what, before].map(|number| js::Expr::int(number.into()));
            (carries != Carries::No).then(|| js::Expr::Array(vec![what, before, is_sure]))
        });
        let sure: Vec<js::Expr> = sure.collect();
        if sure.is_empty() {
            return;
        }
        let args = vec![r.into(), js::Expr::Array(sure)];
        let note = self.call("noteItems", args, Span::default());
        self.when_new(vec![Stmt::expr(note)]);
    }
}
