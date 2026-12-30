//! Machine code in the memory of this process.

use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, default_libcall_names};
use mosaic_base::IndexVec;
use mosaic_low::form::{FnId, Module};
use mosaic_low::with_stack;

use crate::write::{Error, flags, write};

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

/// Machine code for this computer, ready to be called.
pub fn in_memory(module: &Module) -> Result<Code, Error> {
    // The code generator calls itself as deep as the code is nested.
    with_stack(|| {
        let computer = cranelift_native::builder().map_err(|error| Error(error.to_owned()))?;
        let target = computer.finish(flags()?);
        let target = target.map_err(|error| Error(error.to_string()))?;
        let mut builder = JITBuilder::with_isa(target, default_libcall_names());
        for (name, address) in addresses() {
            builder.symbol(name, address);
        }
        let mut out = JITModule::new(builder);
        let (ids, size) = write(module, &mut out)?;
        out.finalize_definitions()?;
        Ok(Code {
            module: Some(out),
            funcs: ids.funcs,
            size,
        })
    })
}
