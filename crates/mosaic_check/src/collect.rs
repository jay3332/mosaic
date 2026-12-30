//! Finds every module, item and import, and gives each an id. Nothing is looked up in them yet.

use std::sync::LazyLock;

use mosaic_base::source::without_ending;
use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::{
    Code, Context, Enum, Expr, ExprKind, Service, Struct, Trait, Ty, TyId, TypeTable, ViewKind,
};
use mosaic_syntax::ast::{self, Ident, Item, ItemKind};
use mosaic_syntax::token::TokenKind;

use crate::checker::{Checker, GlobalInfo, GlobalState, ServiceInfo};
use crate::decl::{
    AliasDecl, AliasState, Def, Entry, FuncInfo, Module, ModuleId, OpaqueDecl, Other, Owner, Place,
    PublicModule, Structural, TypeDef,
};
use crate::hash::{Map, Set};
use crate::index::{DefinitionId, DefinitionKind};
use crate::library::{EVERYTHING, Home, LIBRARY, MODULES, Reach, home_of, name_in, reach};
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
    pub paths: Map<(PackageId, Symbol), ModuleId>,
    /// First parts of paths.
    pub tops: Set<(PackageId, Symbol)>,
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
            self.library.insert(Symbol::new(name), entry);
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
            (crate::body::TEXT_PART, TypeTable::VIEW),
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
            self.library.insert(name, entry);
        }
    }

    fn module(&mut self, file: mosaic_base::FileId, tree: &mut ModuleTree) {
        let entry = &self.project.files[crate::project::FileIx(file.0)];
        let ast = &self.parsed(file).module;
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
            if part == LIBRARY && !is_std && self.is_strict() {
                self.report(
                    Diagnostic::error(
                        "module.name",
                        start,
                        format!("`{}` can't be imported, because `{part}` is the name of the standard library", entry.path),
                    )
                    .note("give it another name, such as `basics`"),
                );
            } else if !good {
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
                    numbers: None,
                    foreign: None,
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
                    home: None,
                    shape: None,
                });
                self.program.services.push(Service {
                    name: ast.name.name,
                    span: ast.name.span,
                    is_library: self.modules[module].is_std,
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
                let mut kinds = ViewKind::ALL.into_iter();
                let kind = kinds.find(|kind| kind.name() == name.name.as_str());
                match (kind.filter(|_| self.modules[module].is_std), other) {
                    // The name means the type of such views, which everybody knows for flat ones.
                    (Some(kind), Def::Other(id)) => {
                        self.lang.every[kind as usize] = Some(id);
                        if kind == ViewKind::Flat {
                            return;
                        }
                        (*name, Def::Type(TypeDef::Plain(kind.ty())))
                    }
                    _ => (*name, other),
                }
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
        if !is_reserved(name.name, self.is_strict()) {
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

    /// Puts what the library exports where others find it: in the prelude, among the services or in a public module, and in the map for the
    /// library itself.
    fn fill_prelude(&mut self) {
        let publics = MODULES.iter().map(|about| PublicModule {
            about,
            names: Map::default(),
            def: None,
        });
        self.publics = publics.collect();
        for (name, entry) in self.library.clone() {
            self.give_home("", name, entry);
        }
        for id in (0..self.modules.len()).map(|i| ModuleId(i as u32)) {
            let module = &self.modules[id];
            if !module.is_std {
                continue;
            }
            let mut names: Vec<(Symbol, Entry)> = module
                .names
                .iter()
                .filter(|(_, e)| e.exported && e.import.is_none())
                .map(|(name, e)| (*name, *e))
                .collect();
            names.retain(|(_, entry)| !matches!(entry.def, Def::Other(id) if self.is_left_out(id)));
            names.sort_by_key(|(_, entry)| entry.span);
            let path = module.path.clone();
            for public in self.publics.iter_mut() {
                if public.about.main() == path {
                    public.def = Some(module.def);
                }
            }
            for (name, entry) in &names {
                self.give_home(&path, *name, *entry);
            }
            if reach(&path) != Reach::Everywhere {
                continue;
            }
            if let Some(name) = name_of_module(&path) {
                let entry = Entry {
                    def: Def::Module(id),
                    exported: true,
                    span: Span::new(self.modules[id].file, 0, 0),
                    import: None,
                };
                self.library.insert(name, entry);
                // `json.encode` and `url.slug` are only there with their module.
                names.retain(|(_, entry)| !matches!(entry.def, Def::Func(_)));
            }
            for (name, entry) in names {
                let old = self.library.insert(name, entry);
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

    /// Puts a name of the library where programs find it, if they do.
    fn give_home(&mut self, path: &str, name: Symbol, entry: Entry) {
        let Some(home) = home_of(path, name.as_str()) else {
            return;
        };
        let module = match home {
            Home::Prelude => {
                self.prelude.insert(name, entry);
                EVERYTHING
            }
            Home::Behind => {
                self.behind_words.insert(name, entry);
                EVERYTHING
            }
            Home::Module(module) => module,
        };
        let name = Symbol::new(name_in(module, name.as_str()));
        let mut publics = self.publics.iter_mut();
        if let Some(public) = publics.find(|public| public.about.name == module) {
            public.names.insert(name, entry);
        }
    }

    /// The definition behind a name.
    pub fn definition_of(&self, def: Def) -> Option<DefinitionId> {
        Some(match def {
            Def::Error => return None,
            Def::Type(TypeDef::Struct(id)) => self.structs[id].def,
            Def::Type(TypeDef::Enum(id)) => self.enums[id].def,
            Def::Type(TypeDef::Alias(id)) => self.aliases[id].def,
            Def::Type(TypeDef::Opaque(id)) => self.opaque_decls[id].def,
            Def::Type(TypeDef::Plain(ty)) => {
                // Those that no file declares have none.
                let kind = ViewKind::of(ty).filter(|kind| *kind != ViewKind::Flat)?;
                self.others[self.lang.every[kind as usize]?].def
            }
            Def::Type(_) => return None,
            Def::Trait(id) => self.traits[id].as_ref()?.def,
            Def::Func(id) => self.funcs[id].def?,
            Def::Const(id) => self.globals[id].def,
            Def::Module(id) => self.modules[id].def,
            Def::Public(id) => self.publics[id].def?,
            Def::Service(id) => self.services[id].place.def,
            Def::Context(id) => self.contexts[id].def,
            Def::Other(id) => self.others[id].def,
        })
    }
}

/// The name of a module of the library whose functions stand behind it: `json.encode(value)`, `url.encode(text)`. Programs know it only as long
/// as they know the whole library.
fn name_of_module(path: &str) -> Option<Symbol> {
    match path {
        "core.json" => Some(sym().json),
        "core.url" => Some(sym().url),
        _ => None,
    }
}

/// Whether a name always means a built-in type. With the small prelude, `image` and the vectors are names like others.
pub(crate) fn is_reserved(name: Symbol, is_strict: bool) -> bool {
    if ["float2", "float3", "float4", "image"].contains(&name.as_str()) {
        return !is_strict;
    }
    static NAMES: LazyLock<Set<Symbol>> = LazyLock::new(|| {
        let others = ["int8", "int16", "uint16", "uint32", "uint64"];
        let names = RESERVED.iter().map(|(name, _)| *name).chain(others);
        let lower = names.filter(|n| n.starts_with(|c: char| c.is_ascii_lowercase()));
        lower.map(Symbol::new).collect()
    });
    NAMES.contains(&name)
}
