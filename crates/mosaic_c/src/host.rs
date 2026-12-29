//! What code of components needs beyond code of plain functions. The part of the generator that makes views implements [`Host`]; without
//! it, everything that needs an instance is reported.

use mosaic_ir::{CellId, Expr, FuncId, ServiceId, TyId};

use crate::code::Fun;
use crate::code::value::{Fx, Val};
use crate::file::Pieces;
use crate::items::{Item, Needs};

/// The frame that a function runs in: an instance of a component, or a block of its views.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Instance {
    /// Its type, as in `App`.
    pub ty: String,
    /// The name of the pointer to it: `self`, or `b` for a block.
    pub name: String,
    /// The way to its `mos_frame`, as in `inst.frame`.
    pub frame: String,
    /// It can be gone while a task goes on that runs in it, so the task keeps it.
    pub is_block: bool,
}

impl Instance {
    /// `App *self`
    pub fn param(&self) -> String {
        format!("{} *{}", self.ty, self.name)
    }
    /// `&self->inst.frame`, given the pointer.
    pub fn frame_of(&self, pointer: &str) -> String {
        match pointer.strip_prefix('&') {
            Some(object) => format!("&{object}.{}", self.frame),
            None => format!("&{pointer}->{}", self.frame),
        }
    }
}

/// A cell that lies in its instance.
pub struct Stored {
    /// `self->rows`
    pub place: String,
    /// Its type.
    pub ty: TyId,
    /// The component may change it where it is.
    pub is_state: bool,
    /// [`Host::changed`] writes something.
    pub is_told: bool,
}

/// Translates what belongs to instances: cells, events, services, views.
pub trait Host: Sync {
    /// Translates a [`mosaic_ir::ExprKind::Cell`], `Token`, `CallService`, `ServiceCell`, `Emit`, `Reload`, `ViewBlock`, `MakeView` or `MakeService`, a
    /// field of a service, or the call of a `ViewBlock`.
    fn expr<'p>(&self, _fun: &mut Fun<'_, 'p>, _e: &'p Expr) -> Option<Val> {
        None
    }
    /// The place of a cell, to change it, and its type.
    fn cell(&self, _fun: &mut Fun<'_, '_>, _cell: CellId) -> Option<(String, TyId)> {
        None
    }
    /// The same for a cell that only lies there: reading it runs nothing, and nobody computes it anew. `None` for all others.
    fn stored(&self, _cell: CellId) -> Option<Stored> {
        None
    }
    /// Writes what has to happen after a cell, or one field of it, was changed.
    fn changed(&self, _fun: &mut Fun<'_, '_>, _cell: CellId, _field: Option<u32>) {}
    /// A pattern gives a cell this value.
    fn bind(&self, _fun: &mut Fun<'_, '_>, _cell: CellId, _val: Val, _ty: TyId) {}
    /// The host for the body of a function of a component, which knows what the names in it mean.
    fn for_function(&self, _func: FuncId) -> Option<Box<dyn Host + '_>> {
        None
    }
    /// The instance or block that a function runs in, which it gets as its first parameter.
    fn instance_of(&self, _needs: &mut Needs, _func: FuncId) -> Option<Instance> {
        None
    }
    /// The pointer to it as an argument, for a call from this body.
    fn instance(&self, _fun: &mut Fun<'_, '_>, _func: FuncId) -> Option<String> {
        None
    }
    /// Lines at the start of a function that declare the frames around its own, as far as `body` names them.
    fn prologue(&self, _needs: &mut Needs, _body: &str) -> String {
        String::new()
    }
    /// The instance that owns the task of a call which is started here, as a `mos_inst *`.
    fn task_owner(&self, _fun: &mut Fun<'_, '_>, _call: &Expr) -> Option<String> {
        None
    }
    /// Starts an async function of a service that a component of the program implements: a `mos_task *`, whose result goes to `out`.
    fn start_service<'p>(
        &self,
        _fun: &mut Fun<'_, 'p>,
        _service: ServiceId,
        _method: u32,
        _args: &'p [Expr],
        _out: Option<&str>,
    ) -> Option<(String, Fx)> {
        None
    }
    /// A call of a library function that works on an instance or on something that the runtime library draws, as in `canvas.line`.
    fn intrinsic<'p>(
        &self,
        _fun: &mut Fun<'_, 'p>,
        _name: &str,
        _args: &'p [Expr],
        _e: &'p Expr,
    ) -> Option<Val> {
        None
    }
    /// Whether everything has to be in one file, because there are pieces that several files would need, and that can only be there once.
    fn is_whole(&self) -> bool {
        false
    }
    /// Writes a piece that belongs to components, with everything that it needs before it.
    fn define(&self, _out: &mut Pieces, _item: Item) {}
    /// Writes a declaration of such a piece, because something needs it that it needs itself.
    fn declare(&self, _out: &mut Pieces, _item: Item) {}
}

/// For programs without components.
pub struct NoHost;

impl Host for NoHost {}
