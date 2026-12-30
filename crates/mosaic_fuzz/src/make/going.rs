//! Views that go away in the same turn as what they show: items of a list in a service, by their position. What looks at them before the views are
//! updated finds nothing there. It is put off, and stops the program only if it is still needed then.

use super::Gen;
use crate::ast::*;
use crate::program::SELF;
use crate::ui::*;

fn joined(word: &str, value: Expr) -> Expr {
    Expr::new(
        Kind::Interpolation(vec![Piece::Text(format!("{word} ")), Piece::Value(value)]),
        Type::Str,
    )
}

fn part(name: Id, kind: PartKind) -> Part {
    Part {
        name,
        kind,
        props: Vec::new(),
        events: Vec::new(),
        consumes: Vec::new(),
        members: Vec::new(),
        root: Vec::new(),
    }
}

/// The service with the list.
#[derive(Clone, Copy)]
struct Shelf {
    part: usize,
    items: Id,
}

impl Shelf {
    fn items(self) -> Expr {
        Expr::new(Kind::Shared(self.part, self.items), INT.list())
    }

    fn item(self, at: Expr) -> Expr {
        Expr::new(Kind::Index(Box::new(self.items()), Box::new(at)), INT)
    }
}

impl Gen {
    /// Adds a list that gets shorter, a component that shows one of its items, and both to the app.
    pub(super) fn add_going(&mut self, app: usize) {
        let count = self.rng.below(3) + 1;
        let shelf = self.shelf(count);
        let less = self.less(shelf);
        let line = self.line(shelf);
        self.p.parts[app].consumes.push(Used::Part(shelf.part));
        let mut views = vec![View::Node(Node {
            name: "Button",
            args: Vec::new(),
            handlers: vec![Handler {
                event: EventName::Library("click"),
                params: Vec::new(),
                key: None,
                body: vec![less],
            }],
            children: Some(vec![View::Text(Expr::text("Less"))]),
        })];
        for at in 0..count {
            let at = Expr::int(at as i64);
            let all = self.lib_value(shelf.items(), "count", INT);
            let line = View::Use(Use {
                part: line,
                props: vec![Prop {
                    prop: 0,
                    named: true,
                    value: PropValue::Value(at.clone()),
                }],
                handlers: Vec::new(),
                extra: Vec::new(),
                children: None,
            });
            let is_there = Cond::Test(Expr::binary(Op::Gt, all, at));
            views.push(View::If(vec![is_there], vec![line], None));
        }
        let shown = super::ui::innermost(&mut self.p.parts[app].root);
        let at = self.rng.below(shown.len() + 1);
        shown.splice(at..at, views);
        if self.chance(40) {
            self.choose(app, shelf, count);
        }
        self.learn();
    }

    /// `service shelf { state items = [3, 1]  func less() { items.pop() } }`
    fn shelf(&mut self, count: usize) -> Shelf {
        let (name, items) = (self.name(), self.name());
        let values = (0..count).map(|_| Expr::int(self.rng.below(5) as i64));
        let first = Expr::new(Kind::List(values.collect()), INT.list());
        let state = Member::State(items, Some(INT.list()), first);
        self.cell_types.push((items, INT.list()));
        self.p.parts.push(Part {
            members: vec![state],
            ..part(name, PartKind::Service(None))
        });
        let part = self.p.parts.len() - 1;
        self.p.items.push(Item::Part(part));
        Shelf { part, items }
    }

    /// The call of its function that takes the last item away.
    fn less(&mut self, shelf: Shelf) -> Stmt {
        let pop = Stmt::Mutate {
            on: Place {
                root: Root::State(shelf.items),
                path: Vec::new(),
                ty: INT.list(),
            },
            name: "pop",
            args: Vec::new(),
            into: None,
        };
        let func = self.func_of(shelf.part, Mode::Plain, Vec::new(), Type::Void, vec![pop]);
        let on = Box::new(Expr::new(Kind::Consumed(shelf.part), Type::Void));
        let args = Vec::new();
        Stmt::Expr(Expr::new(Kind::Method { on, func, args }, Type::Void))
    }

    fn func_of(
        &mut self,
        part: usize,
        mode: Mode,
        params: Vec<Field>,
        result: Type,
        block: Block,
    ) -> usize {
        let name = self.name();
        let func = self.add_func(Func {
            name,
            owner: Owner::Part(part),
            mode,
            generics: Vec::new(),
            params,
            result,
            needs: None,
            this: SELF,
            body: Some(Body::Block(block)),
        });
        self.p.parts[part].members.push(Member::Func(func));
        func
    }

    /// A value that is only there while the list has an item at this position: the item, or a division by how many there are.
    fn value_there(&mut self, shelf: Shelf, at: Expr) -> Expr {
        if self.chance(70) {
            return shelf.item(at);
        }
        let all = self.lib_value(shelf.items(), "count", INT);
        Expr::binary(Op::Div, Expr::int(12), all)
    }

    /// A component that shows the item at a position, and looks at it by itself in some ways.
    fn line(&mut self, shelf: Shelf) -> usize {
        let name = self.upper_name();
        let place = self.field(INT);
        let at = Expr::new(Kind::Member(place.name.expect("a name")), INT);
        let own = self.name();
        let read = Expr::new(Kind::Member(own), INT);
        self.cell_types.push((own, INT));
        let shown = self.value_there(shelf, at.clone());
        self.p.parts.push(Part {
            props: vec![place],
            consumes: vec![Used::Part(shelf.part)],
            members: vec![Member::Computed(own, None, shown)],
            ..part(name, PartKind::Component)
        });
        let line = self.p.parts.len() - 1;
        self.p.items.push(Item::Part(line));
        if self.has.watches {
            let value = match self.chance(50) {
                true => read.clone(),
                false => self.value_there(shelf, at.clone()),
            };
            let says = Stmt::Print(joined("another", value.clone()));
            let watch = Member::Watch(value, vec![says]);
            self.p.parts[line].members.push(watch);
        }
        if self.has.tasks && self.chance(60) {
            self.add_look(line, shelf, at, read.clone());
        }
        self.p.parts[line].root = vec![View::Text(joined("item", read))];
        line
    }

    /// An `async computed` with the item as its argument, or one that reads it in its function.
    fn add_look(&mut self, line: usize, shelf: Shelf, at: Expr, read: Expr) {
        let (params, seen, args) = if self.chance(50) {
            let param = self.field(INT);
            let seen = Expr::var(param.name.expect("a name"), INT);
            let arg = Arg {
                param: 0,
                named: false,
                value: self.value_there(shelf, at),
            };
            (vec![param], seen, vec![arg])
        } else {
            (Vec::new(), read, Vec::new())
        };
        let block = vec![
            Stmt::Print(joined("look", seen.clone())),
            Stmt::Return(Some(seen)),
        ];
        let func = self.func_of(line, Mode::Async, params, INT, block);
        let call = Expr::new(
            Kind::Call {
                func,
                types: Vec::new(),
                written: false,
                args,
            },
            INT,
        );
        let load = Member::Load(self.name(), None, call);
        self.p.parts[line].members.push(load);
    }

    /// The app remembers a position too. One `watch` looks at the item there, and another one mends the position while there are items.
    fn choose(&mut self, app: usize, shelf: Shelf, count: usize) {
        if !self.has.watches {
            return;
        }
        let chosen = self.name();
        let read = Expr::new(Kind::Member(chosen), INT);
        let first = Expr::int(count as i64 - 1);
        self.cell_types.push((chosen, INT));
        let all = self.lib_value(shelf.items(), "count", INT);
        let last = Expr::binary(Op::Sub, all.clone(), Expr::int(1));
        let is_over = Expr::binary(Op::Gt, read.clone(), last.clone());
        let is_any = Expr::binary(Op::Gt, all.clone(), Expr::int(0));
        let place = Place {
            root: Root::State(chosen),
            path: Vec::new(),
            ty: INT,
        };
        let mend = If {
            conds: vec![Cond::Test(is_any), Cond::Test(is_over)],
            then: vec![Stmt::Assign(place, None, last)],
            other: None,
        };
        let mend = Stmt::Expr(Expr::new(Kind::If(Box::new(mend)), Type::Void));
        let item = shelf.item(read);
        let says = Stmt::Print(joined("chosen", item.clone()));
        let mut watches = [
            Member::Watch(item, vec![says]),
            Member::Watch(all, vec![mend]),
        ];
        if self.chance(30) {
            watches.reverse();
        }
        let members = &mut self.p.parts[app].members;
        members.push(Member::State(chosen, None, first));
        members.extend(watches);
    }
}
