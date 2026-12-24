//! What code of components needs beyond code of plain functions. The part of the generator that makes views implements [`Host`]; without
//! it, everything that needs an instance is reported.

use mosaic_ir::{CellId, Expr, FuncId, ServiceId, TyId};

use crate::code::Fun;
use crate::code::value::{Fx, Val};
use crate::items::Needs;

/// Translates what belongs to instances: cells, events, services, views.
pub trait Host: Sync {
    /// Translates a [`mosaic_ir::ExprKind::Cell`], `Token`, `CallService`, `ServiceCell`, `Emit`, `Reload`, `ViewBlock`, `MakeView` or `MakeService`, or a
    /// field of a service.
    fn expr<'p>(&self, _fun: &mut Fun<'_, 'p>, _e: &'p Expr) -> Option<Val> {
        None
    }
    /// The place of a cell, to change it, and its type.
    fn cell(&self, _fun: &mut Fun<'_, '_>, _cell: CellId) -> Option<(String, TyId)> {
        None
    }
    /// Writes what has to happen after a cell, or one field of it, was changed.
    fn changed(&self, _fun: &mut Fun<'_, '_>, _cell: CellId, _field: Option<u32>) {}
    /// A pattern gives a cell this value.
    fn bind(&self, _fun: &mut Fun<'_, '_>, _cell: CellId, _val: Val, _ty: TyId) {}
    /// The parameter for the instance that a function runs in, with its type, as in `App *self`.
    fn instance_param(&self, _needs: &mut Needs, _func: FuncId) -> Option<String> {
        None
    }
    /// The same as an argument, for a call from this body.
    fn instance(&self, _fun: &mut Fun<'_, '_>, _func: FuncId) -> Option<String> {
        None
    }
    /// The instance that owns tasks which are started here, as a `mos_inst *`.
    fn task_owner(&self, _fun: &mut Fun<'_, '_>) -> Option<String> {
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
    /// A function value that captures the instance.
    fn closure<'p>(
        &self,
        _fun: &mut Fun<'_, 'p>,
        _func: FuncId,
        _captures: &'p [Expr],
        _e: &'p Expr,
    ) -> Option<Val> {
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
}

/// For programs without components.
pub struct NoHost;

impl Host for NoHost {}
