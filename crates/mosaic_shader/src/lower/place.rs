//! Places that change.

use mosaic_ir::{BinaryOp, Expr, FuncId, Place, PlaceRoot, PlaceStep};

use super::What;
use super::body::{Body, Known, Val, changes_locals};
use crate::shape::Shape;

impl<'a> Body<'a, '_> {
    /// The positions in a path.
    fn positions(place: &'a Place) -> Vec<&'a Expr> {
        let steps = place.path.iter();
        steps
            .filter_map(|step| match step {
                PlaceStep::Index(e) | PlaceStep::Key(e) => Some(e),
                PlaceStep::Field(_) => None,
            })
            .collect()
    }

    /// Follows a path with positions that have been computed. This is where one that the list doesn't have stops the run.
    fn follow(&mut self, place: &'a Place, positions: &[Val]) -> Val {
        let PlaceRoot::Local(local) = place.root else {
            return self.unsupported("a change of `state`", "Shaders only compute a result.");
        };
        let Some(shape) = self.shapes[local] else {
            return Val::error();
        };
        self.cx.lists_change |= self.cx.shapes.has_list(shape);
        let mut at = Val {
            varies: true,
            ..Val::new(self.name(local), shape)
        };
        let mut positions = positions.iter();
        for step in &place.path {
            at = match step {
                PlaceStep::Field(field) => match self.cx.shapes.field(at.shape, *field) {
                    Some((name, shape)) => Val {
                        shape,
                        text: format!("{}.{name}", at.text),
                        ..at
                    },
                    None => return Val::error(),
                },
                PlaceStep::Index(_) => {
                    let Some(position) = positions.next() else {
                        return Val::error();
                    };
                    if let Shape::Buffer(_) = at.shape {
                        return self.unsupported(
                            "a change of a list of any length",
                            "Every item only gives its own result.",
                        );
                    }
                    self.item(at, position)
                }
                PlaceStep::Key(_) => return Val::error(),
            };
            if at.shape == Shape::Error {
                return at;
            }
        }
        at
    }

    /// `list[position]`. The position is checked here, and the item is read where the text is.
    pub fn item(&mut self, list: Val, position: &Val) -> Val {
        if let Some(bad) = [&list, position].into_iter().find(|v| !v.is_there()) {
            return bad.clone();
        }
        if let Shape::Buffer(number) = list.shape {
            let item = self.cx.shapes.buffers[number as usize];
            let site = self.site(None);
            let text = format!("mo_item_{number}(RUN, {}, {site})", position.text);
            return self.pin(Val {
                is_data: true,
                ..Val::new(text, item)
            });
        }
        let Some((item, count)) = self.cx.shapes.as_list(list.shape) else {
            return Val::error();
        };
        let at = match position.known {
            Some(Known::Int(i)) if (0..i64::from(count)).contains(&i) => i.to_string(),
            _ => {
                let site = self.site(None);
                let text = format!("mo_index(RUN, {}, {count}, {site})", position.text);
                self.pin(Val::new(text, position.shape)).text
            }
        };
        Val {
            shape: item,
            text: format!("{}.at[{at}]", list.text),
            varies: list.varies,
            known: None,
            is_data: list.is_data,
        }
    }

    fn write(&mut self, to: &Val, value: &Val) {
        if to.is_there() && value.is_there() {
            let shape = self.same(to.shape, value.shape);
            if !matches!(shape, Shape::Error | Shape::Void) {
                // In the next round of a loop, there is something else in the same variables.
                let text = self.copied(value, true);
                self.emit(&format!("{} = {text};", to.text));
            }
        }
    }

    pub fn assign(&mut self, place: &'a Place, value: &'a Expr) {
        let mut all = Self::positions(place);
        all.push(value);
        let mut values = self.operands(&all);
        let value = values.pop().expect("it was the last one");
        let to = self.follow(place, &values);
        self.write(&to, &value);
    }

    pub fn assign_op(&mut self, op: BinaryOp, place: &'a Place, value: &'a Expr) {
        let all = Self::positions(place);
        let changes = changes_locals(value);
        let mut values = self.operands(&all);
        if changes {
            values = values
                .into_iter()
                .map(|v| if v.varies { self.pin(v) } else { v })
                .collect();
        }
        let to = self.follow(place, &values);
        let before = if changes {
            self.pin(to.clone())
        } else {
            to.clone()
        };
        let value = self.expr(value);
        let result = self.binary(op, before, value);
        self.write(&to, &result);
    }

    pub fn call_mut(&mut self, func: FuncId, place: &'a Place, args: &'a [Expr]) -> Val {
        let mut all = Self::positions(place);
        let positions = all.len();
        all.extend(args);
        let mut values = self.operands(&all);
        let args = values.split_off(positions);
        let span = self.span;
        let decl = &self.cx.program.funcs[func];
        if let mosaic_ir::FuncBody::Intrinsic(name) = decl.body {
            return self.unsupported(
                &format!("`{name}`"),
                "It has no memory that grows, so a list there always keeps its number of items.",
            );
        }
        if !Body::can_call(self.cx, func, span) {
            return Val::error();
        }
        let to = self.follow(place, &values);
        if let Some(bad) = [&to].into_iter().chain(&args).find(|v| !v.is_there()) {
            return bad.clone();
        }
        let args: Vec<_> = std::iter::once(to.clone()).chain(args).collect();
        let shapes = args.iter().map(|a| a.shape).collect();
        let Some(made) = self.cx.instance(What::Func(func), shapes, span) else {
            return Val::error();
        };
        let value = self.call_made(&made, args);
        if matches!(made.ret, Shape::Void | Shape::Never) {
            self.write(&to, &value);
            if made.ret == Shape::Never {
                self.leave_stopped();
                return Val::never();
            }
            return Val::void();
        }
        let value = self.short(value);
        let part = |body: &Self, i| {
            let (name, shape) = body
                .cx
                .shapes
                .field(value.shape, i)
                .expect("it has two parts");
            Val::new(format!("{}.{name}", value.text), shape)
        };
        let (this, result) = (part(self, 0), part(self, 1));
        self.write(&to, &this);
        result
    }
}
