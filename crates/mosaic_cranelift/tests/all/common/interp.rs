//! What the interpreter says about functions.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;

use mosaic_base::SourceMap;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime, Trap};
use mosaic_ir::{FuncId, Program};

use super::show::show;
use super::{End, Ran};

/// What functions without parameters do. `None` for what the interpreter doesn't finish.
pub fn expected(program: &Rc<Program>, sources: &SourceMap, funcs: &[FuncId]) -> Vec<Option<Ran>> {
    funcs.iter().map(|f| one(program, sources, *f)).collect()
}

fn one(program: &Rc<Program>, sources: &SourceMap, func: FuncId) -> Option<Ran> {
    let options = Options {
        // A loop that makes a text longer and longer takes far more time than its steps say.
        step_limit: Some(200_000),
        ..Options::default()
    };
    let mut runtime = Runtime::new(Rc::clone(program), Box::new(Memory::default()), options);
    // A mistake in the interpreter must not hide what the other functions do.
    let Ok(result) = catch_unwind(AssertUnwindSafe(|| runtime.call(func, &mut []))) else {
        return Some(Ran {
            printed: Vec::new(),
            end: End::Broken("the interpreter panics".into()),
        });
    };
    let world: &mut dyn Any = runtime.platform();
    let printed = world.downcast_mut::<Memory>();
    let printed = printed.map_or_else(Vec::new, |world| std::mem::take(&mut world.printed));
    let end = match result {
        Ok(value) => End::Value(show(program, program.funcs[func].ret, &value)),
        Err(trap) => stop(&trap, sources)?,
    };
    Some(Ran { printed, end })
}

fn stop(trap: &Trap, sources: &SourceMap) -> Option<End> {
    let code = trap.code().name();
    let unfinished = [
        "program.too_deep",
        "program.interrupted",
        // Its values are larger than ours.
        "program.out_of_memory",
        "program.unsupported",
    ];
    if unfinished.contains(&code) {
        return None;
    }
    let known = trap.span().filter(|_| sources.iter().next().is_some());
    Some(End::Stop {
        code: code.to_owned(),
        line: known.map_or(0, |span| sources.file(span.file).line_col(span.start).line),
        message: trap.message().to_owned(),
    })
}
