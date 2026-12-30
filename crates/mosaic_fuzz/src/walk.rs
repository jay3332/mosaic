//! Going through everything in a program.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::ast::*;
use crate::ui::*;

macro_rules! walker {
    ($(#[$doc:meta])* $trait:ident, $lambda:expr $(, $mut:tt)?) => {
        $(#[$doc])*
        #[allow(missing_docs)]
        pub trait $trait {
            /// Called before what is in the expression.
            fn expr(&mut self, _: &$($mut)? Expr) {}
            /// Called before what is in the statement.
            fn stmt(&mut self, _: &$($mut)? Stmt) {}
            /// Called before what is in the pattern.
            fn pat(&mut self, _: &$($mut)? Pat) {}
            /// Called before what is in the block.
            fn block(&mut self, _: &$($mut)? Block) {}
            /// Called before what is in the views.
            fn views(&mut self, _: &$($mut)? Vec<View>) {}
            /// Called before what is in the view.
            fn view(&mut self, _: &$($mut)? View) {}

            fn walk_expr(&mut self, e: &$($mut)? Expr) {
                self.expr(e);
                match &$($mut)? e.kind {
                    Kind::Lit(..) | Kind::None | Kind::Var(_) | Kind::Const(_) | Kind::Member(_)
                    | Kind::Consumed(_) | Kind::Shared(..) | Kind::FuncValue(_) | Kind::Raw(_) => {}
                    Kind::Convert(a) | Kind::Field(a, _) | Kind::Computed(a, _) | Kind::Part(a, _)
                    | Kind::Negate(a) | Kind::Not(a) | Kind::Try(a) | Kind::Refine(_, a) | Kind::Await(a)
                    | Kind::Spawn(a) | Kind::Sleep(a) | Kind::Background(a) => self.walk_expr(a),
                    Kind::Call { args, .. } | Kind::TypeCall { args, .. } | Kind::New(args)
                    | Kind::Case { args, .. } => self.walk_args(args),
                    Kind::Method { on, args, .. } => {
                        self.walk_expr(on);
                        self.walk_args(args);
                    }
                    Kind::Lend(place) => self.walk_place(place),
                    Kind::Library { on, args, .. } => {
                        self.walk_expr(on);
                        if let Some(args) = args {
                            self.walk_lib_args(args);
                        }
                    }
                    Kind::LibraryStatic { args, .. } => self.walk_lib_args(args),
                    Kind::Index(a, b) | Kind::Chain(a, _, b) | Kind::Binary(_, a, b) | Kind::Both(a, b)
                    | Kind::Either(a, b) | Kind::Default(a, b) | Kind::In(a, b) | Kind::Range(a, b, _) => {
                        self.walk_expr(a);
                        self.walk_expr(b);
                    }
                    Kind::Within(a, b, c, _) => {
                        self.walk_expr(a);
                        self.walk_expr(b);
                        self.walk_expr(c);
                    }
                    Kind::Is(a, pat) => {
                        self.walk_expr(a);
                        self.walk_pat(pat);
                    }
                    Kind::Quantifier { over, only, body, .. } => {
                        self.walk_expr(over);
                        if let Some(only) = only {
                            self.walk_expr(only);
                        }
                        self.walk_expr(body);
                    }
                    Kind::If(choice) => {
                        self.walk_conds(&$($mut)? choice.conds);
                        self.walk_block(&$($mut)? choice.then);
                        if let Some(other) = &$($mut)? choice.other {
                            self.walk_block(other);
                        }
                    }
                    Kind::Match(choice) => {
                        self.walk_expr(&$($mut)? choice.on);
                        for arm in &$($mut)? choice.arms {
                            self.walk_pat(&$($mut)? arm.pat);
                            if let Some(guard) = &$($mut)? arm.guard {
                                self.walk_expr(guard);
                            }
                            self.walk_block(&$($mut)? arm.body);
                        }
                    }
                    Kind::List(items) | Kind::Tuple(items) | Kind::Emit(_, items) => {
                        for item in items {
                            self.walk_expr(item);
                        }
                    }
                    Kind::Map(entries) => {
                        for (key, value) in entries {
                            self.walk_expr(key);
                            self.walk_expr(value);
                        }
                    }
                    Kind::With(on, fields) => {
                        self.walk_expr(on);
                        for (_, value) in fields {
                            self.walk_expr(value);
                        }
                    }
                    Kind::Lambda(lambda) => {
                        let lambda = $lambda(lambda);
                        self.walk_body(&$($mut)? lambda.body);
                    }
                    Kind::Apply(on, args) => {
                        self.walk_expr(on);
                        for arg in args {
                            self.walk_expr(arg);
                        }
                    }
                    Kind::Interpolation(parts) => {
                        for part in parts {
                            if let Piece::Value(value) = part {
                                self.walk_expr(value);
                            }
                        }
                    }
                }
            }

            fn walk_args(&mut self, args: &$($mut)? Vec<Arg>) {
                for arg in args {
                    self.walk_expr(&$($mut)? arg.value);
                }
            }

            fn walk_lib_args(&mut self, args: &$($mut)? Vec<LibArg>) {
                for arg in args {
                    self.walk_expr(&$($mut)? arg.value);
                }
            }

            fn walk_conds(&mut self, conds: &$($mut)? Vec<Cond>) {
                for cond in conds {
                    match cond {
                        Cond::Test(e) => self.walk_expr(e),
                        Cond::Let(pat, e) => {
                            self.walk_expr(e);
                            self.walk_pat(pat);
                        }
                    }
                }
            }

            fn walk_pat(&mut self, pat: &$($mut)? Pat) {
                self.pat(pat);
                match pat {
                    Pat::Any | Pat::Name(_) | Pat::None | Pat::Case(_, _, None) => {}
                    Pat::Lit(e) => self.walk_expr(e),
                    Pat::Range(a, b, _) => {
                        self.walk_expr(a);
                        self.walk_expr(b);
                    }
                    Pat::Case(_, _, Some(parts)) | Pat::Tuple(parts) | Pat::Or(parts) => {
                        for part in parts {
                            self.walk_pat(part);
                        }
                    }
                }
            }

            fn walk_body(&mut self, body: &$($mut)? Body) {
                match body {
                    Body::Expr(e) => self.walk_expr(e),
                    Body::Block(block) => self.walk_block(block),
                }
            }

            fn walk_block(&mut self, block: &$($mut)? Block) {
                self.block(block);
                for stmt in block {
                    self.walk_stmt(stmt);
                }
            }

            fn walk_place(&mut self, place: &$($mut)? Place) {
                for step in &$($mut)? place.path {
                    if let Step::Index(e) = step {
                        self.walk_expr(e);
                    }
                }
            }

            fn walk_stmt(&mut self, stmt: &$($mut)? Stmt) {
                self.stmt(stmt);
                match stmt {
                    Stmt::Let { pat, value, other, .. } => {
                        self.walk_expr(value);
                        self.walk_pat(pat);
                        if let Some(other) = other {
                            self.walk_block(other);
                        }
                    }
                    Stmt::Assign(place, _, value) => {
                        self.walk_place(place);
                        self.walk_expr(value);
                    }
                    Stmt::Mutate { on, args, .. } => {
                        self.walk_place(on);
                        self.walk_lib_args(args);
                    }
                    Stmt::MutateOwn { on, args, .. } => {
                        self.walk_place(on);
                        self.walk_args(args);
                    }
                    Stmt::Expr(e) | Stmt::Print(e) | Stmt::Return(Some(e)) => self.walk_expr(e),
                    Stmt::While(conds, body) => {
                        self.walk_conds(conds);
                        self.walk_block(body);
                    }
                    Stmt::For(pat, over, body) => {
                        self.walk_expr(over);
                        self.walk_pat(pat);
                        self.walk_block(body);
                    }
                    Stmt::Defer(body) => self.walk_block(body),
                    Stmt::Return(None) | Stmt::Break | Stmt::Continue | Stmt::Raw(_) => {}
                }
            }

            fn walk_views(&mut self, views: &$($mut)? Vec<View>) {
                self.views(views);
                for view in views {
                    self.walk_view(view);
                }
            }

            fn walk_node_arg(&mut self, arg: &$($mut)? NodeArg) {
                match arg {
                    NodeArg::Value(e) => self.walk_expr(e),
                    NodeArg::Bind(place) => self.walk_place(place),
                    NodeArg::Raw(_) => {}
                }
            }

            fn walk_props(&mut self, props: &$($mut)? Vec<Prop>) {
                for prop in props {
                    match &$($mut)? prop.value {
                        PropValue::Value(e) => self.walk_expr(e),
                        PropValue::Bind(place) => self.walk_place(place),
                    }
                }
            }

            fn walk_view(&mut self, view: &$($mut)? View) {
                self.view(view);
                match view {
                    View::Node(node) => {
                        for (_, arg) in &$($mut)? node.args {
                            self.walk_node_arg(arg);
                        }
                        for handler in &$($mut)? node.handlers {
                            if let Some(of) = &$($mut)? handler.key {
                                self.walk_conds(&$($mut)? of.conds);
                            }
                            self.walk_block(&$($mut)? handler.body);
                        }
                        if let Some(children) = &$($mut)? node.children {
                            self.walk_views(children);
                        }
                    }
                    View::Use(call) => {
                        self.walk_props(&$($mut)? call.props);
                        for (_, arg) in &$($mut)? call.extra {
                            self.walk_node_arg(arg);
                        }
                        for handler in &$($mut)? call.handlers {
                            if let Some(of) = &$($mut)? handler.key {
                                self.walk_conds(&$($mut)? of.conds);
                            }
                            self.walk_block(&$($mut)? handler.body);
                        }
                        if let Some(children) = &$($mut)? call.children {
                            self.walk_views(children);
                        }
                    }
                    View::Text(e) => self.walk_expr(e),
                    View::Let(pat, e) => {
                        self.walk_expr(e);
                        self.walk_pat(pat);
                    }
                    View::If(conds, then, other) => {
                        self.walk_conds(conds);
                        self.walk_views(then);
                        if let Some(other) = other {
                            self.walk_views(other);
                        }
                    }
                    View::Match(on, arms) => {
                        self.walk_expr(on);
                        for (pat, guard, body) in arms {
                            self.walk_pat(pat);
                            if let Some(guard) = guard {
                                self.walk_expr(guard);
                            }
                            self.walk_views(body);
                        }
                    }
                    View::For(pat, over, key, body) => {
                        self.walk_expr(over);
                        self.walk_pat(pat);
                        if let Some(key) = key {
                            self.walk_expr(key);
                        }
                        self.walk_views(body);
                    }
                    View::Provide(_, value, body) => {
                        match value {
                            Provided::Value(e) => self.walk_expr(e),
                            Provided::Service(_, props) => self.walk_props(props),
                        }
                        self.walk_views(body);
                    }
                    View::Slot(_) | View::Raw(_) => {}
                }
            }

            /// Everything in the program: types, functions, constants, components.
            fn walk_program(&mut self, program: &$($mut)? Program) {
                for def in &$($mut)? program.types {
                    match &$($mut)? def.shape {
                        Shape::Struct(fields) => {
                            for field in fields {
                                if let Some(value) = &$($mut)? field.default {
                                    self.walk_expr(value);
                                }
                            }
                        }
                        Shape::Enum(_) => {}
                        Shape::Refined(_, _, cond) => self.walk_expr(cond),
                    }
                }
                for func in &$($mut)? program.funcs {
                    for param in &$($mut)? func.params {
                        if let Some(value) = &$($mut)? param.default {
                            self.walk_expr(value);
                        }
                    }
                    if let Some(body) = &$($mut)? func.body {
                        self.walk_body(body);
                    }
                }
                for item in &$($mut)? program.items {
                    if let Item::Const(_, _, value) = item {
                        self.walk_expr(value);
                    }
                }
                for part in &$($mut)? program.parts {
                    if let PartKind::Context(_, value) = &$($mut)? part.kind {
                        self.walk_expr(value);
                    }
                    for prop in &$($mut)? part.props {
                        if let Some(value) = &$($mut)? prop.default {
                            self.walk_expr(value);
                        }
                    }
                    for member in &$($mut)? part.members {
                        match member {
                            Member::State(_, _, e) | Member::Computed(_, _, e) | Member::Load(_, _, e) => {
                                self.walk_expr(e);
                            }
                            Member::Watch(e, body) => {
                                self.walk_expr(e);
                                self.walk_block(body);
                            }
                            Member::Mount(body) => self.walk_block(body),
                            Member::Func(_) | Member::Raw(_) => {}
                        }
                    }
                    self.walk_views(&$($mut)? part.root);
                }
            }
        }
    };
}

walker!(
    /// Looks at everything in a program.
    Visit,
    <Rc<Lambda> as AsRef<Lambda>>::as_ref
);
walker!(
    /// Changes something in a program.
    Change,
    Rc::<Lambda>::make_mut,
    mut
);

/// Names that are bound in functions, handlers, lambdas and views: everything that can hide a
/// member or an item.
pub fn local_names(program: &Program) -> BTreeSet<Id> {
    #[derive(Default)]
    struct Names(BTreeSet<Id>);
    impl Visit for Names {
        fn expr(&mut self, e: &Expr) {
            match &e.kind {
                Kind::Lambda(lambda) => self
                    .0
                    .extend(lambda.params.iter().filter_map(|(id, _)| *id)),
                Kind::Quantifier { names, .. } => self.0.extend(names),
                _ => {}
            }
        }
        fn stmt(&mut self, stmt: &Stmt) {
            if let Stmt::Mutate {
                into: Some((id, _)),
                ..
            }
            | Stmt::MutateOwn {
                into: Some((id, _)),
                ..
            } = stmt
            {
                self.0.insert(*id);
            }
        }
        fn pat(&mut self, pat: &Pat) {
            if let Pat::Name(id) = pat {
                self.0.insert(*id);
            }
        }
        fn view(&mut self, view: &View) {
            if let View::Node(Node { handlers, .. }) | View::Use(Use { handlers, .. }) = view {
                self.0
                    .extend(handlers.iter().flat_map(|h| h.params.iter().flatten()));
            }
        }
    }
    let mut names = Names::default();
    names.walk_program(program);
    for func in &program.funcs {
        names.0.extend(func.params.iter().filter_map(|p| p.name));
    }
    names.0
}

/// Local names that an expression, statement or block uses.
#[derive(Default)]
pub struct Uses(pub BTreeSet<Id>);

impl Visit for Uses {
    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            Kind::Var(id) => {
                self.0.insert(*id);
            }
            Kind::Lend(place) => {
                if let Root::Local(id) = place.root {
                    self.0.insert(id);
                }
            }
            _ => {}
        }
    }
    fn stmt(&mut self, stmt: &Stmt) {
        if let Stmt::Assign(place, ..)
        | Stmt::Mutate { on: place, .. }
        | Stmt::MutateOwn { on: place, .. } = stmt
            && let Root::Local(id) = place.root
        {
            self.0.insert(id);
        }
    }
}

/// Local names that an expression uses, also those that it binds itself.
pub fn uses(e: &Expr) -> BTreeSet<Id> {
    let mut all = Uses::default();
    all.walk_expr(e);
    all.0
}

/// Local names that statements use, also those that they bind themselves.
pub fn block_uses(block: &Block) -> BTreeSet<Id> {
    let mut all = Uses::default();
    all.walk_block(block);
    all.0
}

/// Whether an expression has all names in it that it uses, such as those of its lambdas.
pub fn has_its_names(e: &Expr) -> bool {
    struct Holes(BTreeSet<Id>);
    impl Visit for Holes {
        fn expr(&mut self, e: &Expr) {
            if let Kind::Chain(_, hole, _) = &e.kind {
                self.0.insert(*hole);
            }
        }
    }
    let used = uses(e);
    if used.is_empty() {
        return true;
    }
    let alone = Program {
        items: vec![Item::Const(0, None, e.clone())],
        ..Program::default()
    };
    // Names for what is in the middle of a `?.`.
    let mut holes = Holes(BTreeSet::new());
    holes.walk_expr(e);
    let bound = local_names(&alone);
    used.is_subset(&(&bound | &holes.0))
}

/// Whether an expression needs nothing that is around it: no names from there, no members, and no
/// services.
pub fn is_alone(e: &Expr) -> bool {
    struct Look(bool);
    impl Visit for Look {
        fn expr(&mut self, e: &Expr) {
            // What a type parameter has isn't known without the call that says what it is.
            let is_open = match &e.kind {
                Kind::TypeCall { of, .. } => of.any(&Type::is_open),
                Kind::Call { types, .. } => types.iter().any(|ty| ty.any(&Type::is_open)),
                _ => false,
            };
            self.0 &= !is_open
                && !matches!(
                    e.kind,
                    Kind::Lend(_)
                        | Kind::Member(_)
                        | Kind::Consumed(_)
                        | Kind::Shared(..)
                        | Kind::Emit(..)
                        | Kind::Await(_)
                        | Kind::Spawn(_)
                        | Kind::Raw(_)
                );
        }
    }
    let mut look = Look(true);
    look.walk_expr(e);
    look.0 && has_its_names(e)
}
