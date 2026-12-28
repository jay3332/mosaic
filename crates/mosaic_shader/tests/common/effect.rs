//! Effects, as long as the language has no `Layer`.

use mosaic_base::Symbol;
use mosaic_ir::visit::VisitorMut;
use mosaic_ir::{FuncBody, Opaque, Program, Ty, TyId};

use super::compile;

/// The program of `effect.mos` with the `Layer` of shaders.
pub fn effects() -> Program {
    with_layer(include_str!("../effect.mos"))
}

/// Puts the `Layer` of shaders in the place of a struct with this name, which has a function `at`.
pub fn with_layer(source: &str) -> Program {
    let mut program = compile(source);
    let is_layer = |ty: &Ty| match ty {
        Ty::Struct(id, _) => program.structs[*id].name.as_str() == "Layer",
        _ => false,
    };
    let from = program.types.iter().find(|(_, ty)| is_layer(ty));
    let from = from.expect("the source has it").0;
    let layer = program.opaques.push(Opaque {
        name: Symbol::new("Layer"),
        foreign: None,
        close: None,
        cancel: None,
    });
    let to = program.types.intern(Ty::Opaque(layer));
    let at = super::find(&program, "Layer.at");
    program.funcs[at].body = FuncBody::Intrinsic(Symbol::new("layer.at"));
    struct Put(TyId, TyId);
    impl VisitorMut for Put {
        fn ty(&mut self, ty: &mut TyId) {
            if *ty == self.0 {
                *ty = self.1;
            }
        }
    }
    let mut put = Put(from, to);
    for func in &mut program.funcs.raw {
        put.func(func);
    }
    program
}
