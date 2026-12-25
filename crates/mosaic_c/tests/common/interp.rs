//! What the interpreter says about functions.

use std::any::Any;
use std::rc::Rc;

use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime};
use mosaic_ir::{FuncId, Program};
use mosaic_text::{Cells, FontDb};

use super::show::show;
use super::{End, Ran};

/// What functions without parameters do. `None` for what the interpreter doesn't finish.
pub fn expected(program: &Rc<Program>, funcs: &[FuncId]) -> Vec<Option<Ran>> {
    let mut out = Vec::new();
    for func in funcs {
        let options = Options {
            step_limit: Some(3_000_000),
            // As wide as the letters of `fake_scene.c` at 16px.
            fonts: Rc::new(|| {
                FontDb::cells(Cells {
                    width: 8.0,
                    height: 16.0,
                    joins: true,
                })
            }),
            ..Options::default()
        };
        let mut runtime = Runtime::new(Rc::clone(program), Box::new(Memory::default()), options);
        // A mistake in the interpreter must not hide what the other functions do.
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            runtime.call(*func, &mut [])
        }));
        let result = match result {
            Ok(result) => result,
            Err(_) => {
                out.push(Some(Ran {
                    printed: Vec::new(),
                    end: End::Broken("the interpreter panics".into()),
                }));
                continue;
            }
        };
        let world: &mut dyn Any = runtime.platform();
        let printed = world
            .downcast_mut::<Memory>()
            .map(|world| std::mem::take(&mut world.printed))
            .unwrap_or_default();
        let end = match result {
            Ok(value) => {
                let text = show(program, program.funcs[*func].ret, &value);
                // The program in C writes it out as one text, too, for which the memory may not be enough.
                if text.len() > 64 << 20 {
                    out.push(None);
                    continue;
                }
                End::Value(text)
            }
            Err(trap) => {
                let code = trap.code().name().to_owned();
                if matches!(
                    code.as_str(),
                    "program.too_deep" | "program.interrupted" | "program.unsupported"
                ) {
                    out.push(None);
                    continue;
                }
                End::Stop {
                    code,
                    line: 0,
                    message: trap.message().to_owned(),
                }
            }
        };
        out.push(Some(Ran { printed, end }.comparable()));
    }
    out
}
