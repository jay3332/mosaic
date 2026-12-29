//! Which functions get a part of a list without a copy.
//!
//! ```text
//! func sum(xs: List<float>) -> float { … }     // looks at the items, and nothing else
//! sum(row.slice(0, 100))
//! ```
//!
//! C gets `sum(const double *xs_at, uint32_t xs_count)`, and the call gives it two numbers of `row`. That is only worth it for a function that gets a
//! part somewhere, and only right if it never needs the list as a whole: to keep it, to change it, or to give it to somebody who does.

use mosaic_base::{Idx, IndexVec};
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{Code, Expr, ExprKind, FuncBody, FuncId, LocalId, Program, intrinsics};

use crate::analysis::target;
use crate::code::flow::{Flow, Reads};
use crate::maps::HashSet;
use crate::parallel::for_each;
use crate::types::layout::{Layouts, Repr};

/// The list, the start and the end of `xs.slice(start, end)`. In `xs.slice(a, b).slice(c, d)` they are `xs`, `a`, `b`, `c` and `d`.
pub(crate) fn cut<'e>(program: &Program, e: &'e Expr) -> Option<Vec<&'e Expr>> {
    let ExprKind::Call(func, _, args) = &e.kind else {
        return None;
    };
    let FuncBody::Intrinsic(name) = &program.funcs[*func].body else {
        return None;
    };
    if intrinsics::normalized(name.as_str()) != "list.slice" {
        return None;
    }
    let mut all = cut(program, &args[0]).unwrap_or_else(|| vec![&args[0]]);
    all.extend(&args[1..]);
    Some(all)
}

/// A parameter of a function.
type At = (FuncId, u32);

/// The parameters that become parts. `is_bound`: somebody else than the code of the program calls this function.
pub(crate) fn parts(
    program: &Program,
    layouts: &Layouts,
    is_bound: impl Fn(FuncId) -> bool + Sync,
) -> Vec<At> {
    let flows: IndexVec<FuncId, Option<Reads>> = for_each(program.funcs.len(), 256, |i| {
        match &program.funcs[FuncId::new(i)].body {
            FuncBody::Expr(body) => Some(Flow::of(program, body).uses),
            _ => None,
        }
    })
    .into_iter()
    .collect();
    let is_held = |of: mosaic_ir::TyId, field: u32| match layouts.get(of).repr {
        Repr::Struct(id) => layouts.is_held(layouts.field_ty(id, field)),
        _ => false,
    };
    let mut wanted: Vec<At> = Vec::new();
    let mut ask = |flow: &Reads| {
        wanted.extend(&flow.cuts);
        wanted.extend(
            (flow.fields.iter())
                .filter(|(_, of, field)| is_held(*of, *field))
                .map(|(at, ..)| at),
        );
        for (local, at) in &flow.passes {
            if flow.lets.iter().any(|(_, part)| part == local) {
                wanted.push(*at);
            }
        }
    };
    flows.iter().flatten().for_each(&mut ask);
    let mut codes = Codes {
        program,
        ask: &mut ask,
    };
    program.comps.iter().for_each(|comp| codes.component(comp));
    program
        .globals
        .iter()
        .for_each(|global| codes.code(&global.value));
    if wanted.is_empty() {
        return Vec::new();
    }

    // First all that could be, then without those that need the whole list because a function that they call does.
    let mut able: HashSet<At> = HashSet::default();
    for (id, f) in program.funcs.iter_enumerated() {
        let has_lanes = |ty| matches!(layouts.get(ty).repr, Repr::Lanes(_));
        if f.is_async
            || f.captures > 0
            || f.owner.is_some()
            || !matches!(f.body, FuncBody::Expr(_))
            || is_bound(id)
            || has_lanes(f.ret)
            || f.locals.iter().any(|local| has_lanes(local.ty))
        {
            continue;
        }
        let first = u32::from(f.inout_self);
        able.extend((first..f.params).filter_map(|p| {
            let is_list = matches!(layouts.get(f.locals[LocalId(p)].ty).repr, Repr::List(_));
            is_list.then_some((id, p))
        }));
    }
    loop {
        let wrong: Vec<At> = (able.iter().copied())
            .filter(|(func, p)| {
                let flow = flows[*func].as_ref().expect("it has a body");
                !flow.only_looks(LocalId(*p), &|func, p| able.contains(&(func, p)))
                    || (flow.has_defer && flow.lets.iter().any(|(from, _)| from.0 == *p))
            })
            .collect();
        if wrong.is_empty() {
            break;
        }
        wrong.iter().for_each(|at| {
            able.remove(at);
        });
    }

    // Of these, the ones that get a part, and whoever they hand it to.
    let mut found: HashSet<At> = HashSet::default();
    while let Some(at) = wanted.pop() {
        if able.contains(&at) && found.insert(at) {
            let flow = flows[at.0].as_ref().expect("it has a body");
            let passes = flow.passes.iter();
            wanted.extend(
                passes
                    .filter(|(local, _)| local.0 == at.1)
                    .map(|(_, to)| to),
            );
        }
    }
    let mut found: Vec<At> = found.into_iter().collect();
    found.sort_unstable();
    found
}

/// The code outside of functions.
struct Codes<'a, F> {
    program: &'a Program,
    ask: &'a mut F,
}

impl<F: FnMut(&Reads)> Visitor for Codes<'_, F> {
    fn code(&mut self, code: &Code) {
        (self.ask)(&Flow::of(self.program, &code.expr).uses);
        read::walk_code(self, code);
    }
}

/// What a call gives to parameters, for [`Flow`]: each argument with the function that really runs.
pub(crate) fn given<'e>(
    program: &Program,
    func: FuncId,
    args: &'e [Expr],
    first: usize,
) -> Vec<(At, &'e Expr)> {
    let func = target(program, func);
    let f = &program.funcs[func];
    if !matches!(f.body, FuncBody::Expr(_)) || args.len() + first > f.params as usize {
        return Vec::new();
    }
    (args.iter().enumerate())
        .map(|(i, arg)| ((func, (i + first) as u32), arg))
        .collect()
}
