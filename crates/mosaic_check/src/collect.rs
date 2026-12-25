//! Finds every module, item and import, and gives each an id. Nothing is looked up in them yet.

use std::sync::LazyLock;

use mosaic_base::source::without_ending;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{Code, Context, Enum, Expr, ExprKind, Service, Struct, Trait, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, Ident, Item, ItemKind};
use mosaic_syntax::token::TokenKind;

use crate::checker::{Checker, GlobalInfo, GlobalState, ServiceInfo};
use crate::decl::{
    AliasDecl, AliasState, Def, Entry, FuncInfo, Imported, Module, ModuleId, OpaqueDecl, Other,
    Owner, Place, Structural, TypeDef,
};
use crate::hash::{Map, Set};
use crate::index::{DefinitionId, DefinitionKind};
use crate::library::{Reach, imported, reach};
use crate::project::{PackageId, STD_PACKAGE};
use crate::syms::sym;

/// Names of types that can't be given to anything else.
pub(crate) const RESERVED: &[(&str, TyId)] = &[
    ("bool", TypeTable::BOOL),
    ("char", TypeTable::CHAR),
    ("deg", TypeTable::DEG),
    ("float", TypeTable::FLOAT),
    ("float32", TypeTable::FLOAT32),
    ("fr", TypeTable::FR),
    ("int", TypeTable::INT),
    ("int64", TypeTable::INT64),
    ("never", TypeTable::NEVER),
    ("px", TypeTable::PX),
    ("string", TypeTable::STR),
    ("uint8", TypeTable::UINT8),
    ("void", TypeTable::VOID),
];

/// Modules by package and path, to find imports.
#[derive(Default)]
pub(crate) struct ModuleTree {
    paths: Map<(PackageId, Symbol), ModuleId>,
    /// First parts of paths.
    tops: Set<(PackageId, Symbol)>,
}

impl<'a> Checker<'a> {
    /// Fills the tables of modules and items, then resolves imports.
    pub fn collect(&mut self) {
        self.built_in();
        let mut tree = ModuleTree::default();
        let files = self.look.files;
        let needed = files.map(|files| crate::needed::needed(self.project, files));
        for file in self.project.files() {
            if needed.as_ref().is_none_or(|n| n.contains(&file)) {
                self.module(file, &mut tree);
            }
        }
        for id in (0..self.modules.len()).map(|i| ModuleId(i as u32)) {
            let ast = self.modules[id].ast;
            for item in &ast.items {
                self.item(id, item);
            }
        }
        self.fill_prelude();
        for id in (0..self.modules.len()).map(|i| ModuleId(i as u32)) {
            self.imports(id, &tree);
        }
        self.well_known();
    }

    /// Types and traits that no file declares.
    fn built_in(&mut self) {
        use mosaic_ir::IntTy as I;
        let nowhere = Span::new(mosaic_base::FileId(0), 0, 0);
        let mut add = |name: &str, def: TypeDef| {
            let entry = Entry {
                def: Def::Type(def),
                exported: true,
                span: nowhere,
                import: None,
            };
            self.prelude.insert(Symbol::new(name), entry);
        };
        for (name, ty) in RESERVED {
            add(name, TypeDef::Plain(*ty));
        }
        for (name, ty) in [
            ("Color", TypeTable::COLOR),
            ("Duration", TypeTable::DURATION),
            ("Ratio", TypeTable::RATIO),
            ("ByteSize", TypeTable::BYTES),
            ("View", TypeTable::VIEW),
            (crate::language::NAME, TypeTable::STR),
            ("ViewFacts", TypeTable::VIEW_REF),
        ] {
            add(name, TypeDef::Plain(ty));
        }
        add("Component", TypeDef::Component);
        add("List", TypeDef::List);
        add("Map", TypeDef::Map);
        add("Set", TypeDef::Set);
        for int in [I::I8, I::I16, I::U16, I::U32, I::U64] {
            let ty = self.program.types.intern(Ty::Int(int));
            add(int.name(), TypeDef::Plain(ty));
        }
        for (index, structural) in Structural::ALL.into_iter().enumerate() {
            let name = Symbol::new(structural.name());
            let id = self.program.traits.push(Trait {
                name,
                generics: Vec::new(),
                methods: Vec::new(),
                span: nowhere,
            });
            assert_eq!(id.0 as usize, index);
            self.traits.push(None);
            let entry = Entry {
                def: Def::Trait(id),
                exported: true,
                span: nowhere,
                import: None,
            };
            self.prelude.insert(name, entry);
        }
    }

    fn module(&mut self, file: mosaic_base::FileId, tree: &mut ModuleTree) {
        let entry = &self.project.files[crate::project::FileIx(file.0)];
        let ast = &self.project.parsed(file).module;
        let path = without_ending(&entry.path).unwrap_or(&entry.path);
        let name = path.replace('/', ".");
        let is_std = entry.package == STD_PACKAGE;
        let start = Span::new(file, 0, 0);
        // Nobody imports a file that is alone, such as `1.mos` for trying something.
        let same_package = |f: &&crate::project::File| f.package == entry.package;
        let is_alone =
            !path.contains('/') && self.project.files.iter().filter(same_package).count() == 1;
        for part in path.split('/').filter(|_| !is_alone) {
            let good = part.starts_with(|c: char| c.is_ascii_lowercase())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && TokenKind::of_word(part).is_name();
            if !good {
                let why = if TokenKind::of_word(part).is_name() {
                    "names of modules start with a lower-case letter and have only letters, digits and `_`"
                } else {
                    "it is a word of the language"
                };
                self.report(
                    Diagnostic::error(
                        "module.name",
                        start,
                        format!("`{}` can't be imported, because `{part}` can't be the name of a module", entry.path),
                    )
                    .note(why),
                );
            }
        }
        let lower = Symbol::new(&name.to_lowercase());
        let def = self.index.define(
            Symbol::new(name.rsplit('.').next().unwrap_or(&name)),
            DefinitionKind::Module,
            start,
            ast.docs.as_deref(),
            None,
        );
        let id = self.modules.push(Module {
            package: entry.package,
            path: name,
            file,
            ast,
            is_std,
            names: Map::default(),
            imports: Vec::new(),
            def,
        });
        if let Some(other) = tree.paths.insert((entry.package, lower), id) {
            let (path, other) = (&self.modules[id].path, &self.modules[other]);
            let message = if *path == other.path {
                let other = &self.project.files[crate::project::FileIx(other.file.0)].path;
                format!(
                    "`{}` and `{other}` are both the module `{path}`",
                    entry.path
                )
            } else {
                let other = &other.path;
                format!(
                    "the modules `{path}` and `{other}` have the same path on systems that don't tell upper from lower case"
                )
            };
            self.report(Diagnostic::error("module.name", start, message));
        }
        let top = path.split('/').next().unwrap_or(path);
        tree.tops.insert((entry.package, Symbol::new(top)));
    }

    fn define(&mut self, item: &Item, name: Ident, kind: DefinitionKind) -> DefinitionId {
        let docs = item.docs.as_deref();
        self.index.define(name.name, kind, name.span, docs, None)
    }

    fn item(&mut self, module: ModuleId, item: &'a Item) {
        let exported = item.exported;
        macro_rules! place {
            ($ast:expr, $def:expr) => {
                Place {
                    ast: $ast,
                    module,
                    exported,
                    def: $def,
                }
            };
        }
        let (name, def) = match &item.kind {
            ItemKind::Import(_)
            | ItemKind::Extend(_)
            | ItemKind::Test(_)
            | ItemKind::Explore(_) => return,
            ItemKind::Const(ast) => {
                let def = self.define(item, ast.name, DefinitionKind::Const);
                let id = self.new_global(
                    ast.name.name,
                    GlobalInfo {
                        ast,
                        module,
                        owner: None,
                        state: GlobalState::New,
                        effects: Vec::new(),
                        uses: Vec::new(),
                        def,
                    },
                );
                (ast.name, Def::Const(id))
            }
            ItemKind::Func(ast) => {
                let def = self.define(item, ast.name, DefinitionKind::Func);
                let info = FuncInfo::written(ast, module, Owner::Module, def, exported);
                let id = self.new_func(ast.name.name, ast.name.span, info);
                self.index.definitions[def].meaning = crate::index::Meaning::Func(id);
                (ast.name, Def::Func(id))
            }
            ItemKind::Kernel(ast) => {
                let def = self.define(item, ast.name, DefinitionKind::Func);
                let id = self.new_kernel(ast, module, def, exported);
                (ast.name, Def::Func(id))
            }
            ItemKind::Struct(ast) => {
                let def = self.define(item, ast.name, DefinitionKind::Struct);
                let id = self.structs.push(place!(ast, def));
                self.program.structs.push(Struct {
                    name: ast.name.name,
                    generics: Vec::new(),
                    fields: Vec::new(),
                    span: ast.name.span,
                });
                (ast.name, Def::Type(TypeDef::Struct(id)))
            }
            ItemKind::Enum(ast) => {
                let def = self.define(item, ast.name, DefinitionKind::Enum);
                let id = self.enums.push(place!(Some(ast), def));
                self.program.enums.push(Enum {
                    name: ast.name.name,
                    generics: Vec::new(),
                    cases: Vec::new(),
                    span: ast.name.span,
                });
                (ast.name, Def::Type(TypeDef::Enum(id)))
            }
            ItemKind::Alias(ast) => {
                let kind = if ast.condition.is_some() {
                    DefinitionKind::Refinement
                } else {
                    DefinitionKind::Alias
                };
                let def = self.define(item, ast.name, kind);
                let id = self.aliases.push(AliasDecl {
                    ast,
                    module,
                    exported,
                    state: AliasState::New,
                    def,
                });
                (ast.name, Def::Type(TypeDef::Alias(id)))
            }
            ItemKind::Trait(ast) => {
                let def = self.define(item, ast.name, DefinitionKind::Trait);
                let id = self.traits.push(Some(place!(ast, def)));
                self.program.traits.push(Trait {
                    name: ast.name.name,
                    generics: Vec::new(),
                    methods: Vec::new(),
                    span: ast.name.span,
                });
                (ast.name, Def::Trait(id))
            }
            ItemKind::IntrinsicType(name, _) => {
                let def = self.define(item, *name, DefinitionKind::Opaque);
                let id = self.opaque_decls.push(OpaqueDecl {
                    name: name.name,
                    module,
                    generics: Vec::new(),
                    item: Some(item),
                    def,
                    library: None,
                    foreign: None,
                });
                (*name, Def::Type(TypeDef::Opaque(id)))
            }
            ItemKind::Context(ast) => {
                let def = self.define(item, ast.name, DefinitionKind::Context);
                let id = self.contexts.push(place!(ast, def));
                let error = Expr::new(ExprKind::Error, TypeTable::ERROR, ast.name.span);
                self.program.contexts.push(Context {
                    name: ast.name.name,
                    ty: TypeTable::ERROR,
                    default: Code::constant(error),
                    span: ast.name.span,
                });
                (ast.name, Def::Context(id))
            }
            ItemKind::Service(ast) if ast.implements.is_none() => {
                let def = self.define(item, ast.name, DefinitionKind::Service);
                let id = self.services.push(ServiceInfo {
                    place: place!(ast, def),
                    members: Map::default(),
                    made: None,
                    is_checked: false,
                    shape: None,
                });
                self.program.services.push(Service {
                    name: ast.name.name,
                    span: ast.name.span,
                    methods: Vec::new(),
                    cells: Vec::new(),
                    default: None,
                });
                (ast.name, Def::Service(id))
            }
            ItemKind::Extern(ast) => {
                self.extern_names(module, item, ast);
                return;
            }
            ItemKind::Component(ast::Component { name, .. })
            | ItemKind::Layout(ast::Primitive { name, .. })
            | ItemKind::Draw(ast::Primitive { name, .. })
            | ItemKind::Platform(ast::Platform { name, .. }) => {
                let def = self.define(item, *name, DefinitionKind::Component);
                let other = self.other(module, item, def);
                if self.modules[module].is_std && name.name.as_str() == "View" {
                    // The name means the type of views.
                    if let Def::Other(id) = other {
                        self.lang.every_view = Some(id);
                    }
                    return;
                }
                (*name, other)
            }
            ItemKind::Service(ast::Service { name, .. })
            | ItemKind::Template(ast::Template { name, .. })
            | ItemKind::Theme(ast::Theme { name, .. })
            | ItemKind::Gesture(ast::Gesture { name, .. })
            | ItemKind::App(ast::App { name, .. }) => {
                let def = self.define(item, *name, DefinitionKind::Other);
                (*name, self.other(module, item, def))
            }
        };
        self.add_name(module, name, def, exported);
    }

    fn other(&mut self, module: ModuleId, item: &'a Item, def: DefinitionId) -> Def {
        Def::Other(self.others.push(Other { module, item, def }))
    }

    pub(crate) fn add_name(&mut self, module: ModuleId, name: Ident, def: Def, exported: bool) {
        if name.name == Symbol::EMPTY {
            return;
        }
        if !self.modules[module].is_std {
            let reported = self.diagnostics.len();
            if self.check_reserved(name) && matches!(def, Def::Type(_)) {
                // It would be the name of a value.
                for diagnostic in &mut self.diagnostics[reported..] {
                    diagnostic.fixes.clear();
                }
            }
        }
        let entry = Entry {
            def,
            exported,
            span: name.span,
            import: None,
        };
        let names = &mut self.modules[module].names;
        let Some(old) = names.get(&name.name).copied() else {
            names.insert(name.name, entry);
            return;
        };
        // Templates of one name can be for different components, which is looked at with them.
        if self.is_template(def) && self.is_template(old.def) {
            if exported && let Some(old) = self.modules[module].names.get_mut(&name.name) {
                old.exported = true;
            }
            return;
        }
        // `app.duplicate` says it.
        if self.is_app(def) && self.is_app(old.def) {
            return;
        }
        self.report(
            Diagnostic::error(
                "name.duplicate",
                name.span,
                format!(
                    "this module already has something with the name `{}`",
                    name.name
                ),
            )
            .label(old.span, "the first one is here"),
        );
    }

    fn is_app(&self, def: Def) -> bool {
        match def {
            Def::Other(id) => matches!(self.others[id].item.kind, ItemKind::App(_)),
            _ => false,
        }
    }

    fn is_template(&self, def: Def) -> bool {
        match def {
            Def::Other(id) => matches!(self.others[id].item.kind, ItemKind::Template(_)),
            _ => false,
        }
    }

    /// Reports the name of a built-in type for something else.
    pub fn check_reserved(&mut self, name: Ident) -> bool {
        if !is_reserved(name.name) {
            return false;
        }
        self.report(
            Diagnostic::error(
                "name.reserved",
                name.span,
                format!(
                    "`{}` always means the built-in type, so nothing else can have this name",
                    name.name
                ),
            )
            .fix(
                FixStatus::Likely,
                "give it another name",
                name.span,
                format!("{}_value", name.name),
            ),
        );
        true
    }

    fn fill_prelude(&mut self) {
        for id in (0..self.modules.len()).map(|i| ModuleId(i as u32)) {
            let module = &self.modules[id];
            if !module.is_std || reach(&module.path) != Reach::Everywhere {
                continue;
            }
            let own = name_of_module(&module.path);
            if let Some(name) = own {
                let entry = Entry {
                    def: Def::Module(id),
                    exported: true,
                    span: Span::new(module.file, 0, 0),
                    import: None,
                };
                self.prelude.insert(name, entry);
            }
            // `json.encode` is only there with its module.
            let is_hidden =
                |name: &Symbol| own.is_some() && [sym().encode, sym().decode].contains(name);
            let mut names: Vec<(Symbol, Entry)> = module
                .names
                .iter()
                .filter(|(name, e)| e.exported && !is_hidden(name))
                .map(|(name, e)| (*name, *e))
                .collect();
            names.sort_by_key(|(_, entry)| entry.span);
            for (name, entry) in names {
                let old = self.prelude.insert(name, entry);
                if let Some(old) = old
                    && name != sym().image
                    && !(self.is_template(old.def) && self.is_template(entry.def))
                {
                    self.report(
                        Diagnostic::error(
                            "name.duplicate",
                            entry.span,
                            format!("the prelude already has something with the name `{name}`"),
                        )
                        .label(old.span, "the first one is here"),
                    );
                }
            }
        }
    }

    // Imports

    fn imports(&mut self, module: ModuleId, tree: &ModuleTree) {
        let ast = self.modules[module].ast;
        for item in &ast.items {
            if let ItemKind::Import(import) = &item.kind {
                self.import(module, item, import, tree);
            }
        }
    }

    fn import(
        &mut self,
        module: ModuleId,
        item: &'a Item,
        import: &'a ast::Import,
        tree: &ModuleTree,
    ) {
        let (Some(first), Some(last)) = (import.path.first(), import.path.last()) else {
            return;
        };
        let whole = first.span.to(last.span);
        let found = self.find_module(module, &import.path, tree);
        let target = match found {
            Some(id) if id == module => {
                self.report(Diagnostic::error(
                    "import.unknown_module",
                    whole,
                    "a module can't import itself",
                ));
                None
            }
            Some(id) => {
                let to = self.modules[id].def;
                self.index.refer(last.span, to);
                Some(id)
            }
            None => {
                // Of what others import, only what matters is there.
                if self.is_looked_at(module) {
                    self.unknown_module(module, item, import, whole, tree);
                }
                None
            }
        };
        let Some(names) = &import.names else {
            let def = target.map_or(Def::Error, Def::Module);
            self.bind_import(module, *last, last.span, def, item, true);
            return;
        };
        for one in names {
            let bound = one.alias.unwrap_or(one.name);
            let def = match target {
                Some(target) => self.import_item(module, one.name, target, item, names.len()),
                None => Def::Error,
            };
            let span = one
                .alias
                .map_or(one.name.span, |a| one.name.span.to(a.span));
            self.bind_import(module, bound, span, def, item, names.len() == 1);
        }
    }

    fn find_module(&self, from: ModuleId, path: &[Ident], tree: &ModuleTree) -> Option<ModuleId> {
        let package = self.modules[from].package;
        let first = path[0].name;
        let find = |package: PackageId, path: &[Ident]| {
            let parts: Vec<&str> = path.iter().map(|p| p.name.as_str()).collect();
            let id = *tree.paths.get(&(package, Symbol::new(&parts.join("."))))?;
            (self.modules[id].path == parts.join(".")).then_some(id)
        };
        // What a module has itself, it can only want from somewhere else: `markdown.mos` can import the `markdown` of the library.
        let mut itself = None;
        if tree.tops.contains(&(package, first)) {
            let found = find(package, path);
            if found != Some(from) {
                return found;
            }
            itself = found;
        }
        let dependencies = &self.project.packages[package].dependencies;
        if let Some((_, on)) = dependencies
            .iter()
            .find(|(name, _)| *name == first.as_str())
        {
            return find(*on, if path.len() == 1 { path } else { &path[1..] });
        }
        if path.len() == 1 && [sym().json, sym().url].contains(&first) {
            return match self.prelude.get(&first)?.def {
                Def::Module(id) => Some(id),
                _ => itself,
            };
        }
        // A part of the library with common names, such as `markdown`, and `std.icons.all`.
        let text: Vec<&str> = path.iter().map(|part| part.name.as_str()).collect();
        let wanted = Reach::Import(&text.join("."));
        let mut modules = self.modules.iter_enumerated();
        let found = modules.find(|(_, m)| m.is_std && reach(&m.path) == wanted);
        found.map(|(id, _)| id).or(itself)
    }

    fn unknown_module(
        &mut self,
        module: ModuleId,
        item: &Item,
        import: &ast::Import,
        whole: Span,
        tree: &ModuleTree,
    ) {
        let text = self.text(whole).to_string();
        let package = self.modules[module].package;
        let mut diagnostic = Diagnostic::error(
            "import.unknown_module",
            whole,
            format!("there is no module `{text}`"),
        );
        // `import cards.TrackRow` for an item of `cards`.
        let (last, before) = import.path.split_last().expect("not empty");
        if import.names.is_none()
            && !before.is_empty()
            && let Some(owner) = self.find_module(module, before, tree)
            && let Some(entry) = self.modules[owner].names.get(&last.name)
            && entry.exported
        {
            let owner = &self.modules[owner].path;
            let dot = Span::new(
                last.span.file,
                before[before.len() - 1].span.end,
                last.span.end,
            );
            self.report(
                diagnostic
                    .note(format!(
                        "`{}` is an item of the module `{owner}`",
                        last.name
                    ))
                    .fix(
                        FixStatus::Certain,
                        format!("import the item `{}`", last.name),
                        dot,
                        format!(".{{{}}}", last.name),
                    ),
            );
            return;
        }
        let mut is_folder = false;
        if tree.tops.contains(&(package, import.path[0].name)) {
            let folder = format!("{}.", import.path[0].name);
            let inside = self.modules.iter().filter(|m| m.package == package);
            let mut inside: Vec<&str> = inside
                .filter(|m| m.path.starts_with(&folder))
                .map(|m| m.path.as_str())
                .collect();
            inside.sort_unstable();
            inside.truncate(5);
            is_folder = text == import.path[0].name.as_str() && !inside.is_empty();
            if is_folder {
                diagnostic = diagnostic.note(format!(
                    "`{text}` is a folder with the modules {}",
                    crate::text::list_of_names(inside.iter())
                ));
            }
        }
        let first = import.path[0].name;
        if first.as_str() == "std" && !tree.tops.contains(&(package, first)) {
            self.report(diagnostic.note(format!(
                "of the standard library only {} are imported; everything else is known without an import",
                crate::text::list_of_names(imported())
            )));
            return;
        }
        let paths = self
            .modules
            .iter()
            .filter(|m| m.package == package && m.path != self.modules[module].path);
        let dependencies = self.project.packages[package].dependencies.iter();
        let known = paths
            .map(|m| m.path.as_str())
            .chain(dependencies.map(|(name, _)| name.as_str()));
        // A module that has moved keeps its last name.
        let last_name = last.name.as_str();
        let moved: Vec<&str> = known
            .clone()
            .filter(|path| path.rsplit('.').next() == Some(last_name))
            .collect();
        let better = match moved[..] {
            [one] => Some(one),
            _ => mosaic_base::diagnostic::closest(&text, known),
        };
        if let Some(better) = better {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("import `{better}`"),
                whole,
                better.to_string(),
            );
        } else if is_folder {
            // That says it.
        } else if self.modules[module].is_std || import.path.len() > 1 {
            diagnostic = diagnostic.note("a path leads from the source root of the package to a file: `cards.track_row` is `cards/track_row.mos`");
        } else {
            diagnostic = diagnostic.note("other packages are listed under `[dependencies]` in mosaic.toml; most of the standard library needs no import");
        }
        let _ = item;
        self.report(diagnostic);
    }

    /// One name of `import a.{…}`.
    fn import_item(
        &mut self,
        module: ModuleId,
        name: Ident,
        target: ModuleId,
        item: &Item,
        count: usize,
    ) -> Def {
        let path = self.modules[target].written_path();
        if let Some(entry) = self.modules[target].names.get(&name.name).copied()
            && entry.import.is_none()
        {
            if entry.exported {
                if let Some(def) = self.definition_of(entry.def) {
                    self.index.refer(name.span, def);
                }
            } else {
                self.not_exported(name, target, entry);
            }
            return entry.def;
        }
        let mut diagnostic = Diagnostic::error(
            "import.unknown_item",
            name.span,
            format!("the module `{path}` has no item `{}`", name.name),
        );
        let inner = format!("{path}.{}", name.name);
        let package = self.modules[target].package;
        let is_module = self
            .modules
            .iter()
            .any(|m| m.package == package && m.path == inner);
        if is_module && count == 1 && package == self.modules[module].package {
            diagnostic = diagnostic.fix(
                FixStatus::Certain,
                format!("import the module `{inner}`"),
                item.span,
                format!("import {inner}"),
            );
        } else if let Some(moved) = self.imported_elsewhere(diagnostic.clone(), module, item, name)
        {
            diagnostic = moved;
        } else {
            let names = self.modules[target].names.iter();
            let names = names.filter(|(_, e)| e.exported && e.import.is_none());
            let mut names: Vec<&str> = names.map(|(name, _)| name.as_str()).collect();
            names.sort_unstable();
            if let Some(better) = crate::text::similar(name.name.as_str(), names.iter().copied()) {
                diagnostic = diagnostic.fix(
                    FixStatus::Likely,
                    format!("import `{better}`"),
                    name.span,
                    better,
                );
            }
        }
        self.report(diagnostic);
        Def::Error
    }

    /// Reports the use of an item that its module keeps to itself.
    pub fn not_exported(&mut self, name: Ident, target: ModuleId, entry: Entry) {
        let path = self.modules[target].written_path();
        let mut diagnostic = Diagnostic::error(
            "import.not_exported",
            name.span,
            format!("`{}` isn't exported by the module `{path}`", name.name),
        )
        .label(entry.span, "declared here");
        let items = &self.modules[target].ast.items;
        let item = items.iter().find(|i| {
            i.span.file == entry.span.file
                && i.span.start <= entry.span.start
                && entry.span.end <= i.span.end
        });
        // The files of other packages are changed by those who write them.
        let from = self.modules.iter().find(|m| m.file == name.span.file);
        let is_own = from.is_some_and(|m| m.package == self.modules[target].package);
        if let Some(item) = item
            && is_own
        {
            diagnostic = diagnostic.fix(
                FixStatus::Likely,
                format!("export `{}`", name.name),
                item.span.at_start(),
                "export ",
            );
        }
        self.report(diagnostic);
    }

    fn bind_import(
        &mut self,
        module: ModuleId,
        name: Ident,
        span: Span,
        def: Def,
        item: &Item,
        alone: bool,
    ) {
        if self.check_reserved(name) {
            return;
        }
        let place = self.modules[module].imports.len() as u32;
        self.modules[module].imports.push(Imported {
            name: name.name,
            span,
            item: item.span,
            alone,
            // What couldn't be found was reported already.
            used: def == Def::Error,
        });
        let entry = Entry {
            def,
            exported: false,
            span: name.span,
            import: Some(place),
        };
        let names = &mut self.modules[module].names;
        if let Some(old) = names.get(&name.name).copied() {
            if old.def == def && old.import.is_some() {
                let mut diagnostic = Diagnostic::warning(
                    "import.unused",
                    span,
                    format!("`{}` is imported twice", name.name),
                )
                .label(old.span, "the first time here");
                if alone {
                    let line = self.whole_line(item.span);
                    diagnostic = diagnostic.fix(FixStatus::Certain, "remove this import", line, "");
                }
                self.modules[module].imports[place as usize].used = true;
                self.report(diagnostic);
                return;
            }
            self.report(
                Diagnostic::error(
                    "name.duplicate",
                    name.span,
                    format!(
                        "this module already has something with the name `{}`",
                        name.name
                    ),
                )
                .label(old.span, "the first one is here")
                .note(format!(
                    "`as` gives an imported item another name: `{} as other`",
                    name.name
                )),
            );
            return;
        }
        names.insert(name.name, entry);
    }

    /// A span with the line break after it, for something that takes whole lines.
    pub fn whole_line(&self, span: Span) -> Span {
        let text = &self.project.sources.file(span.file).text;
        let rest = &text[span.end as usize..];
        let blank = rest.len() - rest.trim_start_matches([' ', '\t', '\r']).len();
        let end = if rest[blank..].starts_with('\n') {
            blank + 1
        } else {
            0
        };
        Span::new(span.file, span.start, span.end + end as u32)
    }

    /// Reports imports that nothing uses. Everything has been checked by now, except for what waits in the library.
    pub fn unused_imports(&mut self) {
        let mut found = Vec::new();
        for (id, module) in self.modules.iter_enumerated() {
            if self.is_known_right(id) {
                continue;
            }
            for (i, import) in module.imports.iter().enumerate() {
                if import.used {
                    continue;
                }
                let mut diagnostic = Diagnostic::warning(
                    "import.unused",
                    import.span,
                    format!("nothing in this module uses `{}`", import.name),
                );
                // When a whole `{…}` is unused, one fix removes it all.
                let others = module
                    .imports
                    .iter()
                    .filter(|other| other.item == import.item);
                let all_unused = others.clone().all(|other| !other.used);
                if import.alone || all_unused {
                    let line = self.whole_line(import.item);
                    diagnostic = diagnostic.fix(FixStatus::Certain, "remove the import", line, "");
                } else {
                    // The comma after the name goes with it, or the one before the last name.
                    let next = module.imports.get(i + 1).filter(|n| n.item == import.item);
                    let before = i
                        .checked_sub(1)
                        .and_then(|p| module.imports.get(p))
                        .filter(|p| p.item == import.item);
                    let span = match (next, before) {
                        (Some(next), _) => {
                            Span::new(import.span.file, import.span.start, next.span.start)
                        }
                        (None, Some(before)) => {
                            Span::new(import.span.file, before.span.end, import.span.end)
                        }
                        (None, None) => import.span,
                    };
                    diagnostic = diagnostic.fix(
                        FixStatus::Certain,
                        format!("remove `{}` from the import", import.name),
                        span,
                        "",
                    );
                }
                found.push(diagnostic);
            }
        }
        self.diagnostics.extend(found);
    }

    /// The definition behind a name.
    pub fn definition_of(&self, def: Def) -> Option<DefinitionId> {
        Some(match def {
            Def::Error => return None,
            Def::Type(TypeDef::Struct(id)) => self.structs[id].def,
            Def::Type(TypeDef::Enum(id)) => self.enums[id].def,
            Def::Type(TypeDef::Alias(id)) => self.aliases[id].def,
            Def::Type(TypeDef::Opaque(id)) => self.opaque_decls[id].def,
            Def::Type(_) => return None,
            Def::Trait(id) => self.traits[id].as_ref()?.def,
            Def::Func(id) => self.funcs[id].def?,
            Def::Const(id) => self.globals[id].def,
            Def::Module(id) => self.modules[id].def,
            Def::Service(id) => self.services[id].place.def,
            Def::Context(id) => self.contexts[id].def,
            Def::Other(id) => self.others[id].def,
        })
    }
}

/// The name of a module of the library whose functions stand behind it: `json.encode(value)`, `url.encode(text)`.
fn name_of_module(path: &str) -> Option<Symbol> {
    match path {
        "core.json" => Some(sym().json),
        "core.url" => Some(sym().url),
        _ => None,
    }
}

/// Whether a name always means a built-in type.
pub(crate) fn is_reserved(name: Symbol) -> bool {
    static NAMES: LazyLock<Set<Symbol>> = LazyLock::new(|| {
        let others = [
            "float2", "float3", "float4", "image", "int8", "int16", "uint16", "uint32", "uint64",
        ];
        let names = RESERVED.iter().map(|(name, _)| *name).chain(others);
        let lower = names.filter(|n| n.starts_with(|c: char| c.is_ascii_lowercase()));
        lower.map(Symbol::new).collect()
    });
    NAMES.contains(&name)
}
