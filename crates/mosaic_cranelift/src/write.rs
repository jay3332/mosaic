//! What machine code in memory and in object files have in common: every function and all data of a module, written into an output.

use std::fmt;

use cranelift_codegen::settings::{self, Configurable, SetError};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, Linkage, Module as Output, ModuleError};
use mosaic_base::IndexVec;
use mosaic_low::core::Core;
use mosaic_low::form::{Data, DataId as LowData, Module, Name};

use crate::func::{Found, Ids, Writer, signature};

/// Why there is no machine code. It is a mistake of the compiler, or this computer isn't supported.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(pub(crate) String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<ModuleError> for Error {
    fn from(error: ModuleError) -> Self {
        Self(format!("{error:?}"))
    }
}
impl From<SetError> for Error {
    fn from(error: SetError) -> Self {
        Self(error.to_string())
    }
}

/// How code is made, on every computer.
pub(crate) fn flags() -> Result<settings::Flags, Error> {
    let mut flags = settings::builder();
    for (name, value) in [
        ("opt_level", "speed"),
        ("regalloc_algorithm", "backtracking"),
        ("is_pic", "true"),
        ("use_colocated_libcalls", "false"),
        ("preserve_frame_pointers", "true"),
        ("enable_probestack", "true"),
        ("probestack_strategy", "inline"),
        (
            "enable_verifier",
            if cfg!(debug_assertions) {
                "true"
            } else {
                "false"
            },
        ),
    ] {
        flags.set(name, value)?;
    }
    Ok(settings::Flags::new(flags))
}

/// The function or variable of the core in the output.
pub(crate) fn core_id(out: &mut impl Output, ids: &mut Ids, core: Core) -> Found {
    if let Some((_, found)) = ids.core.iter().find(|(known, _)| *known == core) {
        return *found;
    }
    const FITS: &str = "the core has each name once";
    let found = match core.sign() {
        Some(sign) => {
            let signature = signature(out, &sign);
            Found::Func(
                out.declare_function(core.name(), Linkage::Import, &signature)
                    .expect(FITS),
            )
        }
        None => Found::Data(
            out.declare_data(core.name(), Linkage::Import, false, false)
                .expect(FITS),
        ),
    };
    ids.core.push((core, found));
    found
}

/// Writes everything, and says where it is and how many bytes all functions have together.
pub(crate) fn write(module: &Module, out: &mut impl Output) -> Result<(Ids, usize), Error> {
    let mut ids = Ids {
        funcs: IndexVec::new(),
        data: IndexVec::new(),
        core: Vec::new(),
    };
    for func in module.funcs.iter() {
        let signature = signature(out, &func.sign);
        let id = out.declare_function(func.name.as_str(), Linkage::Local, &signature)?;
        ids.funcs.push(id);
    }
    for data in module.data.iter() {
        let id = out.declare_data(data.name.as_str(), Linkage::Local, data.can_change, false)?;
        ids.data.push(id);
    }
    for (id, data) in module.data.iter_enumerated() {
        write_data(out, &mut ids, id, data)?;
    }
    let (mut context, mut shared) = (out.make_context(), FunctionBuilderContext::new());
    let mut size = 0;
    for (id, func) in module.funcs.iter_enumerated() {
        context.func.signature = signature(out, &func.sign);
        let builder = FunctionBuilder::new(&mut context.func, &mut shared);
        Writer::new(module, func, out, &mut ids, builder).write();
        out.define_function(ids.funcs[id], &mut context)?;
        size += context
            .compiled_code()
            .map_or(0, |code| code.code_buffer().len());
        out.clear_context(&mut context);
    }
    Ok((ids, size))
}

fn write_data(out: &mut impl Output, ids: &mut Ids, id: LowData, data: &Data) -> Result<(), Error> {
    let mut description = DataDescription::new();
    description.define(data.bytes.clone().into_boxed_slice());
    description.set_align(data.align.into());
    for (at, name) in &data.addresses {
        let found = match name {
            Name::Func(id) => Found::Func(ids.funcs[*id]),
            Name::Data(id) => Found::Data(ids.data[*id]),
            Name::Core(core) => core_id(out, ids, *core),
        };
        write_address(out, &mut description, *at, found);
    }
    Ok(out.define_data(ids.data[id], &description)?)
}

/// Puts the address of something at a place in data.
pub(crate) fn write_address(out: &mut impl Output, data: &mut DataDescription, at: u32, of: Found) {
    match of {
        Found::Func(id) => {
            let func = out.declare_func_in_data(id, data);
            data.write_function_addr(at, func);
        }
        Found::Data(id) => {
            let to = out.declare_data_in_data(id, data);
            data.write_data_addr(at, to, 0);
        }
    }
}
