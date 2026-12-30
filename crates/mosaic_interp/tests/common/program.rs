//! Themes, the app, and what the standard library says about built-in functions.

use mosaic_base::Symbol;
use mosaic_ir::builder::make;
use mosaic_ir::{
    App, BlockId, Code, CompId, CompKind, Expr, ExprKind, FuncId, Provided, Theme, Token, Ty, TyId,
    TypeTable as T, View, Window,
};
use mosaic_syntax::ast::{self, ArgKind, ItemKind, StmtKind, ThemeEntry, TypeKind, TypeMember};

use super::lower::{Env, Lower};

/// A function or property that is built in.
#[derive(Clone)]
pub struct BuiltIn {
    /// The name of a type, and that of the function: `canvas.arc`.
    pub name: String,
    pub params: Vec<ast::Param>,
    pub ret: Option<ast::Type>,
    pub is_mutating: bool,
}

impl Lower {
    /// Remembers what a module adds to types.
    pub fn learn(&mut self, module: &ast::Module) {
        for item in &module.items {
            let ItemKind::Extend(extend) = &item.kind else {
                continue;
            };
            let TypeKind::Named(path, _) = &extend.ty.kind else {
                continue;
            };
            let of = path.parts[0].name;
            for member in &extend.members {
                let (name, made) = match member {
                    TypeMember::Computed {
                        is_intrinsic: true,
                        name,
                        ty,
                        ..
                    } => (
                        name.name,
                        BuiltIn {
                            name: String::new(),
                            params: Vec::new(),
                            ret: Some(ty.clone()),
                            is_mutating: false,
                        },
                    ),
                    TypeMember::Func(f) if f.is_intrinsic && !f.is_static => {
                        let made = BuiltIn {
                            name: String::new(),
                            params: f.params.clone(),
                            ret: f.ret.clone(),
                            is_mutating: f.is_mutating,
                        };
                        (f.name.name, made)
                    }
                    _ => continue,
                };
                let full = format!("{}.{name}", of.as_str().to_lowercase());
                self.built_ins
                    .insert((of, name), BuiltIn { name: full, ..made });
            }
        }
    }

    /// What the library has for values of a type, by name.
    pub fn built_in(&self, ty: TyId, name: Symbol) -> Option<BuiltIn> {
        let program = &self.b.program;
        let of: Symbol = match program.types.get(ty) {
            Ty::Opaque(id) => program.opaques[*id].name,
            Ty::Rendered(_) => "TestView".into(),
            Ty::Struct(id, _) => program.structs[*id].name,
            Ty::Enum(id, _) => program.enums[*id].name,
            _ => {
                *self
                    .types
                    .iter()
                    .find(|(name, known)| {
                        **known == ty && !["Bytes", "Words"].contains(&name.as_str())
                    })?
                    .0
            }
        };
        self.built_ins.get(&(of, name)).cloned()
    }

    /// Calls one, with the value that it belongs to.
    pub fn call_built_in(
        &mut self,
        env: &mut Env,
        of: &BuiltIn,
        value: Expr,
        args: &[(Option<Symbol>, &ast::Expr)],
    ) -> Expr {
        let ret = of.ret.as_ref().map_or(T::VOID, |ty| self.ty(ty));
        let mut types = vec![value.ty];
        let mut values = vec![value];
        for (i, param) in of.params.iter().enumerate() {
            let ty = self.ty(param.ty.as_ref().expect("a type"));
            let given = args.iter().find(|(name, _)| *name == Some(param.name.name));
            let given = given
                .or_else(|| args.get(i).filter(|(name, _)| name.is_none()))
                .map(|(_, e)| *e);
            let value = match given {
                Some(e) => self.expr(env, e, Some(ty)),
                None => self.expr(
                    &mut Env::new(None, T::VOID),
                    param.default.as_ref().expect("an argument"),
                    Some(ty),
                ),
            };
            types.push(ty);
            values.push(value);
        }
        let func = self.library(&of.name, &types, ret);
        make(ExprKind::Call(func, vec![], values), ret)
    }

    /// `layout` and `draw`: their parameters are properties, and one of their functions does the work.
    pub fn primitive(&mut self, id: CompId, primitive: &ast::Primitive) {
        for f in &primitive.funcs {
            let func = self.infos[id].funcs[&f.name.name];
            self.body(func, f);
            match f.name.name.as_str() {
                "arrange" => self.comp(id).kind = CompKind::Layout(func),
                "paint" => self.comp(id).kind = CompKind::Draw(func),
                _ => {}
            }
        }
    }

    /// The tokens of the first theme are those of all.
    pub fn theme(&mut self, theme: &ast::Theme, span: mosaic_base::Span) {
        // The library isn't here: a theme that extends `Base` has only its own tokens.
        let base = theme.base.as_ref();
        let base = base.filter(|base| base.parts[0].name != "Base");
        let base = base.map(|base| {
            let themes = &self.b.program.themes;
            themes
                .iter()
                .find(|other| other.name == base.parts[0].name)
                .expect("the other theme")
                .clone()
        });
        let is_first = self.b.program.themes.is_empty();
        let mut made = base.unwrap_or_else(|| Theme {
            name: theme.name.name,
            values: Default::default(),
            spans: Default::default(),
            span,
        });
        made.name = theme.name.name;
        for entry in &theme.entries {
            let ThemeEntry::Group(group, entries) = entry else {
                panic!("only groups")
            };
            for entry in entries {
                let ThemeEntry::Token(token) = entry else {
                    panic!("only tokens")
                };
                let name = Symbol::from(format!("{}.{}", group.name, token.name.name).as_str());
                let ty = token.ty.as_ref().map(|ty| self.ty(ty));
                let known = self
                    .b
                    .program
                    .tokens
                    .iter()
                    .position(|token| token.name == name);
                let ty = ty.or(known.map(|at| self.b.program.tokens.raw[at].ty));
                let value = self.expr(&mut Env::new(None, T::VOID), &token.value, ty);
                match known {
                    Some(at) => made.values.raw[at] = value,
                    None => {
                        assert!(is_first, "{name} isn't in the first theme");
                        self.b.program.tokens.push(Token {
                            name,
                            ty: value.ty,
                            derived: None,
                        });
                        made.values.push(value);
                        made.spans.push(span);
                    }
                }
            }
        }
        self.b.program.themes.push(made);
    }

    /// `color.accent`
    pub fn token(&self, group: Symbol, name: Symbol) -> Option<Expr> {
        let name = Symbol::from(format!("{group}.{name}").as_str());
        let (id, token) = self
            .b
            .program
            .tokens
            .iter_enumerated()
            .find(|(_, token)| token.name == name)?;
        Some(make(ExprKind::Token(id), token.ty))
    }

    /// Windows, routes and services. The first theme is that of the app, and the last its dark one.
    pub fn app(&mut self, app: &ast::App, span: mosaic_base::Span) {
        if self.b.program.themes.is_empty() {
            let theme = Theme {
                name: "Plain".into(),
                values: Default::default(),
                spans: Default::default(),
                span,
            };
            self.b.program.themes.push(theme);
        }
        let mut provides = Vec::new();
        for (name, value) in &app.provides {
            let mut env = Env::new(None, T::VOID);
            let ExprKind::MakeService(comp, props) = self.expr(&mut env, value, None).kind else {
                panic!("a call makes a service")
            };
            let props = props
                .into_iter()
                .map(|(cell, value)| (cell, Code::constant(value)))
                .collect();
            provides.push((self.services[&name.parts[0].name], Provided { comp, props }));
        }
        let mut routes = Vec::new();
        for route in app.all_routes() {
            let pattern = route.address().expect("an address without values");
            let params: Vec<&str> = pattern
                .split('/')
                .filter_map(|part| part.strip_prefix([':', '*']))
                .collect();
            let comp = self.wrapper(
                &format!("route {pattern}"),
                &params,
                std::slice::from_ref(&route.shows),
            );
            routes.push(mosaic_ir::Route {
                pattern: pattern.to_owned(),
                places: vec![pattern.to_owned()],
                comp,
                is_many: false,
                items: None,
            });
        }
        let mut windows = Vec::new();
        for window in &app.windows {
            let args = window.args.iter().map(|arg| {
                let ArgKind::Value { name, value, .. } = &arg.kind else {
                    panic!("a value")
                };
                let value = self.expr(&mut Env::new(None, T::VOID), value, None);
                (name.expect("a name").name, value)
            });
            let args = args.collect();
            let views: Vec<ast::Expr> = window
                .body
                .stmts
                .iter()
                .map(|stmt| match &stmt.kind {
                    StmtKind::Expr(e) => e.clone(),
                    other => panic!("not a view: {other:?}"),
                })
                .collect();
            let comp = self.wrapper(window.name.name.as_str(), &[], &views);
            windows.push(Window {
                name: window.name.name,
                comp,
                args,
                titles: Vec::new(),
            });
        }
        let (theme, dark_theme) = (
            mosaic_ir::ThemeId(0),
            mosaic_ir::ThemeId(self.b.program.themes.len() as u32 - 1),
        );
        // Those for terminals only if somebody says so.
        let themes = &self.b.program.themes;
        let named = |setting: &str, other| {
            let mut settings = app
                .settings
                .iter()
                .filter(|(name, _)| name.name.as_str() == setting);
            let Some((_, value)) = settings.next() else {
                return other;
            };
            let ast::ExprKind::Name(name) = &value.kind else {
                panic!("the name of a theme")
            };
            let mut all = themes
                .iter_enumerated()
                .filter(|(_, theme)| theme.name == *name);
            all.next().expect("a theme with this name").0
        };
        let terminal_theme = named("terminal_theme", theme);
        let terminal_dark_theme = named("terminal_dark_theme", dark_theme);
        self.b.program.app = Some(App {
            name: app.name.name,
            id: "org.example.app".into(),
            title: app.name.name.to_string(),
            titles: Vec::new(),
            version: "1".into(),
            icon: None,
            targets: Vec::new(),
            theme,
            dark_theme,
            terminal_theme,
            terminal_dark_theme,
            follows_text_size: false,
            size_themes: 0,
            contrast_themes: Some(0),
            fidelity: Default::default(),
            optimize: Default::default(),
            windows,
            routes,
            contexts: Vec::new(),
            files: Vec::new(),
            own_answer: None,
            site: None,
            schemes: Vec::new(),
            file_types: Vec::new(),
            once: None,
            reasons: Vec::new(),
            on_stop: None,
            is_command: false,
            provides,
            span,
        });
    }

    /// A component around views, with strings that they know as `route.name`.
    fn wrapper(&mut self, name: &str, params: &[&str], views: &[ast::Expr]) -> CompId {
        let id = self.component(name.into());
        for param in params {
            let cell = self.b.cell(id, param, T::STR, mosaic_ir::CellKind::Prop);
            self.comp(id).props.push(mosaic_ir::Prop {
                cell,
                default: None,
            });
            self.infos[id]
                .cells
                .insert(format!("route.{param}").as_str().into(), cell);
        }
        let stmts: Vec<ast::Stmt> = views
            .iter()
            .map(|e| ast::Stmt {
                kind: StmtKind::Expr(e.clone()),
                span: e.span,
            })
            .collect();
        let views: Vec<View> = self.views(&Env::new(Some(id), T::VOID), &stmts);
        self.comp(id).blocks[BlockId(0)].views = views;
        id
    }

    /// `Router()`: a component whose view is that of the route.
    pub fn router(&mut self) -> CompId {
        if let Some(id) = self.comps.get(&"Router".into()) {
            return *id;
        }
        let id = self.component("Router".into());
        let service = self.services[&"router".into()];
        let path = self
            .b
            .cell(id, "path", T::STR, mosaic_ir::CellKind::Service(service, 0));
        self.comp(id).consumes.push(service);
        let find: FuncId = self.library("router.view", &[T::STR], T::VIEW);
        let value = make(
            ExprKind::Call(find, vec![], vec![make(ExprKind::Cell(path), T::STR)]),
            T::VIEW,
        );
        let value = Code::constant(value);
        self.comp(id).blocks[BlockId(0)].views = vec![View::Slot {
            value,
            span: Default::default(),
        }];
        id
    }
}
