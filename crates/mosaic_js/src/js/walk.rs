//! Going through trees.

macro_rules! walker {
    ($(#[$meta:meta])* $Trait:ident, $module:ident $(, $m:tt)?) => {
        $(#[$meta])*
        pub trait $Trait {
            /// An expression. Overriding it means calling [`$module::expr`] to go on inside.
            fn expr(&mut self, e: &$($m)? Expr) {
                $module::expr(self, e);
            }
            /// A list of statements with a scope of its own.
            fn stmts(&mut self, stmts: &$($m)? Vec<Stmt>) {
                $module::stmts(self, stmts);
            }
            /// A statement.
            fn stmt(&mut self, s: &$($m)? Stmt) {
                $module::stmt(self, s);
            }
            /// A function.
            fn func(&mut self, f: &$($m)? Func) {
                $module::func(self, f);
            }
            /// What a declaration names.
            fn binding(&mut self, b: &$($m)? Binding) {
                $module::binding(self, b);
            }
        }

        /// Goes on with what is inside of something.
        pub mod $module {
            use super::super::tree::{Binding, Expr, Func, Prop, Stmt, StmtKind};
            use super::$Trait;

            /// Parts of an expression, in the order in which they run.
            pub fn expr<V: $Trait + ?Sized>(v: &mut V, e: &$($m)? Expr) {
                match e {
                    Expr::Undefined
                    | Expr::Null
                    | Expr::Bool(_)
                    | Expr::Num(_)
                    | Expr::Big(_)
                    | Expr::Str(_)
                    | Expr::Regex(_)
                    | Expr::Raw(_)
                    | Expr::Var(_)
                    | Expr::Global(_)
                    | Expr::This
                    | Expr::Hole
                    | Expr::Yield(None) => {}
                    Expr::Template(parts) => {
                        for e in &$($m)? parts.1 {
                            v.expr(e);
                        }
                    }
                    Expr::Array(items) | Expr::Seq(items) => {
                        for e in items {
                            v.expr(e);
                        }
                    }
                    Expr::Object(props) => {
                        for prop in props {
                            match prop {
                                Prop::Named(_, e) | Prop::Text(_, e) | Prop::Spread(e) => v.expr(e),
                                Prop::Computed(a, b) => {
                                    v.expr(a);
                                    v.expr(b);
                                }
                                Prop::Getter(_, f) => v.func(f),
                            }
                        }
                    }
                    Expr::Func(f) => v.func(f),
                    Expr::Unary(_, a)
                    | Expr::Update { of: a, .. }
                    | Expr::Member(a, ..)
                    | Expr::Spread(a)
                    | Expr::Yield(Some(a))
                    | Expr::YieldAll(a)
                    | Expr::Await(a) => v.expr(a),
                    Expr::Binary(_, sides) | Expr::Assign(_, sides) | Expr::Index(sides, _) => {
                        v.expr(&$($m)? sides.0);
                        v.expr(&$($m)? sides.1);
                    }
                    Expr::Cond(parts) => {
                        v.expr(&$($m)? parts.0);
                        v.expr(&$($m)? parts.1);
                        v.expr(&$($m)? parts.2);
                    }
                    Expr::Call(call) | Expr::New(call) => {
                        v.expr(&$($m)? call.callee);
                        for e in &$($m)? call.args {
                            v.expr(e);
                        }
                    }
                }
            }

            /// Every statement.
            pub fn stmts<V: $Trait + ?Sized>(v: &mut V, stmts: &$($m)? Vec<Stmt>) {
                for s in stmts {
                    v.stmt(s);
                }
            }

            /// Parts of a statement.
            pub fn stmt<V: $Trait + ?Sized>(v: &mut V, s: &$($m)? Stmt) {
                match &$($m)? s.kind {
                    StmtKind::Expr(e) | StmtKind::Throw(e) | StmtKind::Return(Some(e)) => v.expr(e),
                    StmtKind::Return(None) | StmtKind::Break(_) | StmtKind::Continue(_) => {}
                    StmtKind::Let(_, parts) => {
                        for (name, value) in parts {
                            if let Some(e) = value {
                                v.expr(e);
                            }
                            v.binding(name);
                        }
                    }
                    StmtKind::If(test, then, or_else) => {
                        v.expr(test);
                        v.stmts(then);
                        v.stmts(or_else);
                    }
                    StmtKind::Block(body) => v.stmts(body),
                    StmtKind::For(f) => {
                        if let Some(s) = &$($m)? f.first {
                            v.stmt(s);
                        }
                        if let Some(e) = &$($m)? f.test {
                            v.expr(e);
                        }
                        v.stmts(&$($m)? f.body);
                        if let Some(e) = &$($m)? f.next {
                            v.expr(e);
                        }
                    }
                    StmtKind::ForOf(f) => {
                        v.expr(&$($m)? f.items);
                        v.binding(&$($m)? f.item);
                        v.stmts(&$($m)? f.body);
                    }
                    StmtKind::While(test, body) => {
                        v.expr(test);
                        v.stmts(body);
                    }
                    StmtKind::DoWhile(body, test) => {
                        v.stmts(body);
                        v.expr(test);
                    }
                    StmtKind::Label(_, body) => v.stmt(body),
                    StmtKind::Try(t) => {
                        v.stmts(&$($m)? t.body);
                        if let Some((name, body)) = &$($m)? t.catch {
                            if let Some(name) = name {
                                v.binding(name);
                            }
                            v.stmts(body);
                        }
                        if let Some(body) = &$($m)? t.finally {
                            v.stmts(body);
                        }
                    }
                }
            }

            /// Parameters with their defaults, and what a function does.
            pub fn func<V: $Trait + ?Sized>(v: &mut V, f: &$($m)? Func) {
                for (name, default) in &$($m)? f.params {
                    v.binding(name);
                    if let Some(e) = default {
                        v.expr(e);
                    }
                }
                v.stmts(&$($m)? f.body);
            }

            /// Names inside of a name, with their defaults.
            pub fn binding<V: $Trait + ?Sized>(v: &mut V, b: &$($m)? Binding) {
                match b {
                    Binding::Var(_) => {}
                    Binding::Array(parts, _) => {
                        for part in parts {
                            let Some((name, default)) = part else {
                                continue;
                            };
                            v.binding(name);
                            if let Some(e) = default {
                                v.expr(e);
                            }
                        }
                    }
                    Binding::Object(parts) => {
                        for (_, name, default) in parts {
                            v.binding(name);
                            if let Some(e) = default {
                                v.expr(e);
                            }
                        }
                    }
                }
            }
        }
    };
}

use super::tree::{Binding, Expr, Func, Stmt, Var};

walker! {
    /// Looks at a tree.
    Visit, read
}
walker! {
    /// Changes a tree.
    VisitMut, write, mut
}

/// Calls `f` for every variable that a declaration names.
pub fn declared(b: &Binding, f: &mut dyn FnMut(Var)) {
    match b {
        Binding::Var(var) => f(*var),
        Binding::Array(parts, rest) => {
            for (name, _) in parts.iter().flatten() {
                declared(name, f);
            }
            if let Some(var) = rest {
                f(*var);
            }
        }
        Binding::Object(parts) => {
            for (_, name, _) in parts {
                declared(name, f);
            }
        }
    }
}
