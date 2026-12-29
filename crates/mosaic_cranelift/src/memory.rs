//! Machine code in the memory of this process.

use std::fmt;

use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable, SetError};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{
    DataDescription, FuncId, Linkage, Module as Output, ModuleError, default_libcall_names,
};
use mosaic_base::IndexVec;
use mosaic_low::core::Core;
use mosaic_low::form::{Data, DataId as LowData, FnId, Module, Name};
use mosaic_low::with_stack;

use crate::func::{Found, Ids, Writer, signature};

/// Why there is no machine code. It is a mistake of the compiler, or this computer isn't supported.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error(String);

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

macro_rules! addresses {
    (
        functions { $($f:ident($($p:ident),*) $(-> $r:ident)?;)* }
        stops { $($s:ident($($q:ident),*);)* }
        variables { $($v:ident)* }
    ) => {
        mod c {
            // Only their addresses are used, so nothing is said about their parameters.
            unsafe extern "C" {
                $(pub fn $f();)*
                $(pub fn $s();)*
                $(pub static $v: u8;)*
            }
        }
        /// Where everything in the core is.
        fn addresses() -> Vec<(&'static str, *const u8)> {
            vec![
                $((stringify!($f), c::$f as *const u8),)*
                $((stringify!($s), c::$s as *const u8),)*
                $((stringify!($v), &raw const c::$v),)*
            ]
        }
    };
}
mosaic_low::core_table!(addresses);

/// Machine code in memory. It is gone when this is dropped, so nothing of it may run then.
pub struct Code {
    module: Option<JITModule>,
    funcs: IndexVec<FnId, FuncId>,
    /// How many bytes all functions have together.
    pub size: usize,
}

impl Code {
    /// The address of a function.
    pub fn function(&self, id: FnId) -> *const u8 {
        let module = self.module.as_ref().expect("it is there until the end");
        module.get_finalized_function(self.funcs[id])
    }
}

impl Drop for Code {
    fn drop(&mut self) {
        if let Some(module) = self.module.take() {
            // SAFETY: whoever drops this doesn't call anything in it any more.
            unsafe { module.free_memory() };
        }
    }
}

/// How code is made for this computer.
fn target() -> Result<OwnedTargetIsa, Error> {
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
    let computer = cranelift_native::builder().map_err(|error| Error(error.to_owned()))?;
    (computer.finish(settings::Flags::new(flags))).map_err(|error| Error(error.to_string()))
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

/// Machine code for this computer, ready to be called.
pub fn in_memory(module: &Module) -> Result<Code, Error> {
    // The code generator calls itself as deep as the code is nested.
    with_stack(|| write(module))
}

fn write(module: &Module) -> Result<Code, Error> {
    let mut builder = JITBuilder::with_isa(target()?, default_libcall_names());
    for (name, address) in addresses() {
        builder.symbol(name, address);
    }
    let mut out = JITModule::new(builder);
    let mut ids = Ids {
        funcs: IndexVec::new(),
        data: IndexVec::new(),
        core: Vec::new(),
    };
    for func in module.funcs.iter() {
        let signature = signature(&out, &func.sign);
        let id = out.declare_function(func.name.as_str(), Linkage::Local, &signature)?;
        ids.funcs.push(id);
    }
    for data in module.data.iter() {
        let id = out.declare_data(data.name.as_str(), Linkage::Local, data.can_change, false)?;
        ids.data.push(id);
    }
    for (id, data) in module.data.iter_enumerated() {
        write_data(&mut out, &mut ids, id, data)?;
    }
    let (mut context, mut shared) = (out.make_context(), FunctionBuilderContext::new());
    let mut size = 0;
    for (id, func) in module.funcs.iter_enumerated() {
        context.func.signature = signature(&out, &func.sign);
        let builder = FunctionBuilder::new(&mut context.func, &mut shared);
        Writer::new(module, func, &mut out, &mut ids, builder).write();
        out.define_function(ids.funcs[id], &mut context)?;
        size += context
            .compiled_code()
            .map_or(0, |code| code.code_buffer().len());
        out.clear_context(&mut context);
    }
    out.finalize_definitions()?;
    Ok(Code {
        module: Some(out),
        funcs: ids.funcs,
        size,
    })
}

fn write_data(out: &mut JITModule, ids: &mut Ids, id: LowData, data: &Data) -> Result<(), Error> {
    let mut description = DataDescription::new();
    description.define(data.bytes.clone().into_boxed_slice());
    description.set_align(data.align.into());
    for (at, name) in &data.addresses {
        let found = match name {
            Name::Func(id) => Found::Func(ids.funcs[*id]),
            Name::Data(id) => Found::Data(ids.data[*id]),
            Name::Core(core) => core_id(out, ids, *core),
        };
        match found {
            Found::Func(id) => {
                let func = out.declare_func_in_data(id, &mut description);
                description.write_function_addr(*at, func);
            }
            Found::Data(id) => {
                let to = out.declare_data_in_data(id, &mut description);
                description.write_data_addr(*at, to, 0);
            }
        }
    }
    Ok(out.define_data(ids.data[id], &description)?)
}
