//! Tasks: code that waits, and goes on in another turn.
//!
//! For most questions `await` is only a call whose result can be anything. The state graph looks closer ([`Machine::follows`]). It runs a function
//! up to a point where it waits, which is a [`Cut`]: this way ends here, and what the cells are then is kept. To see what happens when the
//! function goes on, it runs once more from the start. What it does on the way lies in the past and doesn't matter. When it comes to the point,
//! the present begins ([`Machine::arrive`]).

use mosaic_base::Span;
use mosaic_ir::{Code, Expr, ExprKind, FuncBody, FuncId, Program, ServiceId, Ty, TyId, visit};
use mosaic_solver::Formula;

use super::{Cells, Frame, Machine};
use crate::math::is_false;
use crate::scope::Scope;
use crate::value::Value;

/// How large a condition is that is written down often.
const LONGEST_CONDITION: usize = 3;

/// What code waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Waits {
    /// The result of a function of a service. Its implementation may have it at once.
    Service,
    /// Time, or a frame.
    Time,
    /// Something outside of the program. It never comes in the same turn.
    Outside,
    /// Works in the background. They arrive in a later turn, with values that were certain when they were started.
    Work,
    /// Tasks that were started before: `await task` and `await (a(), b())`. They may have ended.
    Tasks,
}

/// An async function that code calls without waiting for it.
#[derive(Clone, Debug)]
pub struct Started {
    /// The function.
    pub func: FuncId,
    /// What it captured.
    pub captures: Vec<Value>,
    /// Its arguments.
    pub args: Vec<Value>,
    /// The instance that it runs in.
    pub scope: Option<Scope>,
}

/// A way through code that ends where it waits.
#[derive(Clone, Debug)]
pub(crate) struct Cut {
    /// When this way is taken.
    pub when: Formula,
    cells: Cells,
}

/// The values of all cells at some time.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    cells: Cells,
    services: u32,
}

impl Moment {
    /// Whether nothing but names in blocks has a value of its own.
    pub fn is_untouched(&self, program: &Program) -> bool {
        self.cells.iter().all(|((_, id), (scope, _))| {
            let comp = &program.comps[scope.instance().comp];
            comp.cells[*id].block.is_some()
        })
    }
}

/// What functions read that name a `let` of a view: such a cell is set when views are made and updated.
#[derive(Clone, Debug, Default)]
pub(crate) enum Updated {
    /// No function of the state graph runs, only code of views, and everything is what it is now.
    #[default]
    Now,
    /// The views were updated before the turn began, and the program didn't stop.
    Before,
    /// The views were updated last when the cells were like this.
    Then(Moment),
    /// Nobody keeps track of it.
    Sometime,
}

impl Machine<'_> {
    /// `await task`
    pub(super) fn await_task(&mut self, task: &Expr, ty: TyId, frame: &mut Frame) -> Value {
        // Tasks that aren't called right here were started before.
        let is_call = matches!(
            task.kind,
            ExprKind::Call(..)
                | ExprKind::CallMut(..)
                | ExprKind::CallValue(..)
                | ExprKind::CallService(..)
                | ExprKind::Background(..)
        );
        let arrivals = self.arrivals;
        self.waits = (!is_call).then_some(Waits::Tasks);
        self.is_awaited = is_call;
        let value = match &task.kind {
            ExprKind::Tuple(tasks) if self.follows => self.start_tasks(tasks, frame),
            _ => self.expr(task, frame),
        };
        self.is_awaited = false;
        let waits = self.waits.take();
        if self.arrivals != arrivals {
            frame.begin_here();
        }
        if is_false(&self.path) {
            return Value::Void;
        }
        if !self.follows {
            self.services_change();
            let effects = self.effects.clone();
            return effects.wait(self, waits.unwrap_or(Waits::Outside), value, ty);
        }
        let Some(waits) = waits else {
            // It ran right here, with everything that it waited for.
            return value;
        };
        let value = match waits {
            Waits::Tasks => self.any("what a task gives", ty),
            _ => value,
        };
        self.awaited_calls = match &task.kind {
            ExprKind::Tuple(tasks) => tasks.len(),
            _ => 1,
        };
        let effects = self.effects.clone();
        let value = effects.wait(self, waits, value, ty);
        if self.arrivals != arrivals {
            frame.begin_here();
        }
        value
    }

    /// `(a(), b())` after `await`. If all of them are calls of something outside of the program, that is what the code waits for: the last of
    /// the answers. Otherwise it waits for tasks.
    fn start_tasks(&mut self, tasks: &[Expr], frame: &mut Frame) -> Value {
        let mut all = None;
        let mut values = Vec::new();
        for (i, task) in tasks.iter().enumerate() {
            self.waits = None;
            values.push(self.expr(task, frame));
            let waits = self.waits.take();
            let before = if i == 0 { waits } else { all };
            all = match (before, waits) {
                (None | Some(Waits::Tasks), _) | (_, None | Some(Waits::Tasks)) => None,
                (Some(Waits::Work), Some(Waits::Work)) => Some(Waits::Work),
                // Only what works give by themselves is known.
                (Some(Waits::Outside | Waits::Work), _)
                | (_, Some(Waits::Outside | Waits::Work)) => Some(Waits::Outside),
                (Some(Waits::Service), _) | (_, Some(Waits::Service)) => Some(Waits::Service),
                (Some(Waits::Time), Some(Waits::Time)) => Some(Waits::Time),
            };
        }
        self.waits = Some(all.unwrap_or(Waits::Tasks));
        Value::parts(values)
    }

    /// What code waits for that waits for a function of a service. Only time passes in `clock.sleep`, unless the program has a clock of its own.
    pub(super) fn waits_for(&self, service: ServiceId, method: u32) -> Waits {
        let comps = self.program.comps.iter();
        let mut bodies = comps
            .filter_map(|comp| comp.implements.as_ref())
            .filter(|implements| implements.service == service)
            .map(|implements| {
                let method = implements.methods.get(method as usize);
                method.map(|func| &self.program.funcs[*func].body)
            })
            .peekable();
        let is_time = |body: Option<&FuncBody>| matches!(body, Some(FuncBody::Intrinsic(name)) if is_clock(name.as_str()));
        if bodies.peek().is_some() && bodies.all(is_time) {
            Waits::Time
        } else {
            Waits::Service
        }
    }

    /// Calls a function of the program from code. If nobody waits for it, only its start belongs to this code.
    pub(super) fn call_or_start(
        &mut self,
        id: FuncId,
        captures: &[Value],
        args: Vec<Value>,
        scope: Option<&Scope>,
        is_awaited: bool,
    ) -> (Value, Option<Value>) {
        let func = &self.program.funcs[id];
        if !self.follows || !func.is_async {
            let result = self.call_with(id, captures, args, scope);
            if self.follows && is_awaited {
                // `i => load(i)` gives a task that has been started.
                self.waits = Some(Waits::Tasks);
            }
            return result;
        }
        if let FuncBody::Expr(_) = &func.body {
            if is_awaited {
                let result = self.call_with(id, captures, args, scope);
                self.waits = None;
                return result;
            }
            let effects = self.effects.clone();
            let captures = captures.to_vec();
            let scope = scope.cloned();
            let started = Started {
                func: id,
                captures,
                args,
                scope,
            };
            effects.start(self, started);
            return (self.opaque(), None);
        }
        let result = self.call_with(id, captures, args, scope);
        self.waits = Some(match &func.body {
            FuncBody::Intrinsic(name) if is_clock(name.as_str()) => Waits::Time,
            _ => Waits::Outside,
        });
        result
    }

    /// This way ends here. Another run goes on from here.
    pub(crate) fn cut(&mut self) {
        let when = std::mem::replace(&mut self.path, Formula::FALSE);
        if !is_false(&when) {
            self.cuts.push(Cut {
                when,
                cells: self.cells.clone(),
            });
        }
    }

    /// Runs code of a task of its own. Afterwards the cells are what they are when it waits or has ended, and the code that started it goes on.
    pub(crate) fn as_task(&mut self, f: impl FnOnce(&mut Self)) {
        let path = self.path.clone();
        let cuts = std::mem::take(&mut self.cuts);
        let calls = std::mem::take(&mut self.calls);
        f(self);
        let ways = std::mem::replace(&mut self.cuts, cuts);
        self.calls = calls;
        let mut ways = ways.into_iter();
        if is_false(&self.path)
            && let Some(last) = ways.next_back()
        {
            self.cells = last.cells;
        }
        for way in ways {
            let cells = self.cells.clone();
            self.cells = self.join_cells(&way.when, &way.cells, &cells);
        }
        self.path = path;
    }

    /// The cells are what they are now if a condition holds, and otherwise what they were before.
    pub(crate) fn join_moments(&mut self, when: &Formula, before: &Moment) {
        if !crate::math::is_true(when) {
            let now = self.cells.clone();
            self.cells = self.join_cells(when, &now, &before.cells);
        }
    }

    /// A variable for a condition that is written down often, unless it is short.
    pub(crate) fn short_name(&mut self, formula: &Formula) -> Formula {
        if crate::math::is_larger_than(formula, LONGEST_CONDITION) {
            self.g.cx.name(formula)
        } else {
            formula.clone()
        }
    }

    /// Sets a cell, although no code of the program does.
    pub(crate) fn set_cell(&mut self, scope: &Scope, id: mosaic_ir::CellId, value: Value) {
        self.write_cell_quietly(scope, id, value);
    }

    /// Waits for the call of an `async computed`.
    pub(crate) fn load(&mut self, call: &Code, scope: &Scope) -> Value {
        let mut frame = Frame::new(&call.locals, Some(scope.clone()));
        match (&call.expr.kind, self.program.types.get(call.expr.ty)) {
            (ExprKind::Await(_), _) => self.expr(&call.expr, &mut frame),
            (_, Ty::Task(ty)) => self.await_task(&call.expr, *ty, &mut frame),
            _ => self.await_task(&call.expr, call.expr.ty, &mut frame),
        }
    }

    /// What happened so far lies in the past. Now the cells are as at this moment, and only names of the blocks around the code are kept.
    pub(crate) fn arrive(&mut self, now: &Moment) {
        self.arrivals += 1;
        let mut cells = (*now.cells).clone();
        for (key, (scope, value)) in self.cells.iter() {
            let cell = &self.program.comps[scope.instance().comp].cells[key.1];
            if cell.block.is_some() {
                cells.insert(*key, (scope.clone(), value.clone()));
            }
        }
        self.cells = std::rc::Rc::new(cells);
        self.set_time_of_services(now.services);
    }

    /// The cells as they are now.
    pub fn moment(&self) -> Moment {
        Moment {
            cells: self.cells.clone(),
            services: self.time_of_services(),
        }
    }

    /// Does something as if it were another time.
    pub fn at_moment<T>(&mut self, moment: &Moment, f: impl FnOnce(&mut Self) -> T) -> T {
        let now = self.moment();
        self.go_to(moment);
        let result = f(self);
        self.go_to(&now);
        result
    }

    /// The cells are as at this moment.
    pub fn go_to(&mut self, moment: &Moment) {
        self.cells = moment.cells.clone();
        self.set_time_of_services(moment.services);
    }

    /// Whether some ways ended since there were so many cuts.
    pub(super) fn was_cut(&self, before: usize) -> bool {
        self.cuts.len() > before
    }

    /// A loop whose body waits.
    pub(super) fn waits_inside(&self, code: &Expr) -> bool {
        struct Finder(bool);
        impl visit::read::Visitor for Finder {
            fn expr(&mut self, e: &Expr) {
                self.0 |= matches!(e.kind, ExprKind::Await(_));
                if !self.0 {
                    visit::read::walk_expr(self, e);
                }
            }
        }
        let mut finder = Finder(false);
        visit::read::Visitor::expr(&mut finder, code);
        self.follows && finder.0
    }

    /// The calls that are active, outermost first: which function, and where it is called.
    pub(crate) fn chain(&self) -> &[(FuncId, Span)] {
        &self.calls
    }
}

fn is_clock(name: &str) -> bool {
    let name = name.rsplit('.').next().unwrap_or(name);
    matches!(name, "sleep" | "frame")
}
