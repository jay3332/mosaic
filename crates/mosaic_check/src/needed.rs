//! Which files matter when an editor looks at a few of them: see [`crate::Look::files`].

use mosaic_base::source::without_ending;
use mosaic_base::{FileId, Span, Symbol};
use mosaic_syntax::ast::{
    Const, ExternItem, Func, FuncBody, Import, Item, ItemKind, Member, MemberKind, Module, Param,
    ThemeEntry, TypeKind, TypeMember,
};
use mosaic_syntax::token::TokenKind;

use crate::hash::{Map, Set};
use crate::project::{FileIx, PackageId, Project};

/// The files that a few files need: the library, what they import, and what the declarations in there mention. Also themes,
/// whose tokens are known everywhere, the app, of which there is only one, and what extends a type that is among all that.
///
/// What is said about these files must be the same as if all were there. So those join that something can be said about: files that have
/// a name which is written here, because an import could be missing, and files with functions that change what they are called on,
/// because all functions with such a name count as one of them.
pub(crate) fn needed(project: &Project, of: &Set<FileId>) -> Set<FileId> {
    let mut finder = Finder {
        project,
        paths: Map::with_capacity_and_hasher(project.files.len(), Default::default()),
        found: Set::default(),
        open: Vec::new(),
    };
    let written = written(project, of);
    let own: Vec<(PackageId, &str)> = own_paths(project, of);
    // Themes, the app, and what extends the library. Others wait until the type is known to be needed.
    let mut extending = Vec::new();
    let root = project.root();
    for file in project.files() {
        let entry = &project.files[FileIx(file.0)];
        let path = without_ending(&entry.path).unwrap_or(&entry.path);
        finder.paths.insert((entry.package, path), file);
        if project.is_std(file) {
            finder.found.insert(file);
            continue;
        }
        let clashes = |own: &(PackageId, &str)| own.0 == entry.package && is_same(own.1, path);
        if written.contains(&entry.name) || own.iter().any(clashes) {
            finder.add(file);
        }
        let outline = project.outline(file);
        if outline.is_for_all
            || outline.has_app && root.is_none_or(|root| entry.package == root)
            || outline.names.iter().any(|name| written.contains(name))
        {
            finder.add(file);
        }
        let items = &project.tree(file).items;
        extending.extend(outline.extending.iter().map(|i| (file, &items[*i as usize])));
    }
    for file in of {
        finder.add(*file);
        // All of its code is checked, so all that it imports matters.
        let module = project.tree(*file);
        for import in imports(module) {
            finder.import(*file, import);
        }
    }
    let mut waiting: Vec<(FileId, Option<FileId>)> = Vec::new();
    for (file, item) in extending {
        match finder.extended(file, item) {
            Extended::Here => {}
            Extended::Of(other) => waiting.push((file, Some(other))),
            Extended::Library => waiting.push((file, None)),
        }
    }
    loop {
        while let Some(file) = finder.open.pop() {
            finder.follow(file);
        }
        waiting.retain(|(file, of)| {
            let is_needed = of.is_none_or(|of| finder.found.contains(&of));
            if is_needed {
                finder.add(*file);
            }
            !is_needed
        });
        if finder.open.is_empty() {
            return finder.found;
        }
    }
}

/// The files that import one of these files of the same package, which is where others see first what has changed in it.
pub fn importers(project: &Project, of: &[FileId]) -> Vec<FileId> {
    let is_own = |package: PackageId, import: &Import| {
        let name = import.path.last().map(|part| part.name);
        of.iter().any(|file| {
            let entry = &project.files[FileIx(file.0)];
            let path = without_ending(&entry.path).unwrap_or(&entry.path);
            let parts = import.path.iter().map(|part| part.name.as_str());
            entry.package == package && Some(entry.name) == name && parts.eq(path.split('/'))
        })
    };
    let files = project.files().filter(|file| !of.contains(file));
    let users = files.filter(|file| {
        let package = project.package(*file);
        !project.is_std(*file) && imports(project.tree(*file)).any(|i| is_own(package, i))
    });
    users.collect()
}

/// Whether nothing is different in a file but code, so that others see it as before.
pub fn is_same_outside(before: &Project, after: &Project, file: FileId) -> bool {
    let is_there = |project: &Project| project.files().any(|there| there == file);
    is_there(before) == is_there(after) && outside(before, file) == outside(after, file)
}

/// The text of a file without the code in it.
fn outside(project: &Project, file: FileId) -> Vec<&str> {
    let text = &*project.sources.file(file).text;
    let mut code = Vec::new();
    for item in &project.tree(file).items {
        code_of(item, &mut code);
    }
    let mut start = 0;
    let mut parts = Vec::with_capacity(code.len() + 1);
    for code in code {
        parts.extend(text.get(start..code.start as usize));
        start = code.end as usize;
    }
    parts.extend(text.get(start..));
    parts
}

/// What looks at other files have to know of a file. It is found once, after the file was parsed.
#[derive(Debug)]
pub(crate) struct Outline {
    /// The names that its items give to the module.
    names: Box<[Symbol]>,
    /// It has a theme, or functions that change what they are called on.
    is_for_all: bool,
    has_app: bool,
    /// Which of its items extend a type.
    extending: Box<[u32]>,
}

impl Outline {
    pub fn of(module: &Module) -> Self {
        let mut found = Vec::new();
        let mut extending = Vec::new();
        for (i, item) in module.items.iter().enumerate() {
            names(item, &mut |name| found.push(name));
            if matches!(item.kind, ItemKind::Extend(_)) {
                extending.push(i as u32);
            }
        }
        let has = |is_one: fn(&Item) -> bool| module.items.iter().any(is_one);
        Self {
            names: found.into(),
            is_for_all: has(changes_itself) || has(|item| matches!(item.kind, ItemKind::Theme(_))),
            has_app: has(|item| matches!(item.kind, ItemKind::App(_))),
            extending: extending.into(),
        }
    }
}

/// All names that are written in some files, with those in strings.
fn written(project: &Project, files: &Set<FileId>) -> Set<Symbol> {
    let mut found = Set::default();
    for file in files.iter().filter(|file| !project.is_std(**file)) {
        let text = &project.sources.file(*file).text;
        for token in &project.parsed(*file).tokens {
            if token.kind.is_word() || token.kind == TokenKind::StrName {
                let word = &text[token.span.start as usize..token.span.end as usize];
                found.insert(Symbol::new(word.trim_start_matches('$')));
            }
        }
    }
    found
}

/// The packages of some files, with their paths as they are imported.
fn own_paths<'a>(project: &'a Project, files: &Set<FileId>) -> Vec<(PackageId, &'a str)> {
    let files = files.iter().filter(|file| !project.is_std(**file));
    let paths = files.map(|file| {
        let entry = &project.files[FileIx(file.0)];
        let path = without_ending(&entry.path).unwrap_or(&entry.path);
        (entry.package, path)
    });
    paths.collect()
}

/// Whether two paths are the same on systems that don't tell upper from lower case.
fn is_same(a: &str, b: &str) -> bool {
    let lower = |text: &str| {
        text.chars()
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    a.eq_ignore_ascii_case(b) || !(a.is_ascii() && b.is_ascii()) && lower(a) == lower(b)
}

/// The names that an item gives to its module, as in [`crate::collect`].
fn names(item: &Item, out: &mut impl FnMut(Symbol)) {
    let name = match &item.kind {
        ItemKind::Import(_) | ItemKind::Extend(_) | ItemKind::Test(_) | ItemKind::Explore(_) => {
            return;
        }
        ItemKind::Extern(of) => {
            for item in &of.items {
                out(match item {
                    ExternItem::Type { name, .. } | ExternItem::Const(_, name, _) => name.name,
                    ExternItem::Struct(_, of) => of.name.name,
                    ExternItem::Func(of, _) => of.name.name,
                });
            }
            return;
        }
        ItemKind::Const(of) => of.name,
        ItemKind::Func(of) => of.name,
        ItemKind::Kernel(of) => of.name,
        ItemKind::Struct(of) => of.name,
        ItemKind::Enum(of) => of.name,
        ItemKind::Alias(of) => of.name,
        ItemKind::Trait(of) => of.name,
        ItemKind::IntrinsicType(name, _) => *name,
        ItemKind::Context(of) => of.name,
        ItemKind::Service(of) => of.name,
        ItemKind::Component(of) => of.name,
        ItemKind::Layout(of) | ItemKind::Draw(of) => of.name,
        ItemKind::Platform(of) => of.name,
        ItemKind::Template(of) => of.name,
        ItemKind::Theme(of) => of.name,
        ItemKind::Gesture(of) => of.name,
        ItemKind::App(of) => of.name,
    };
    out(name.name);
}

/// Whether an item has functions that change what they are called on.
fn changes_itself(item: &Item) -> bool {
    let types = |members: &[TypeMember]| {
        let mut members = members.iter();
        members.any(|member| matches!(member, TypeMember::Func(func) if func.is_mutating))
    };
    let instances = |members: &[Member]| {
        let mut members = members.iter();
        members.any(|member| matches!(&member.kind, MemberKind::Func(func) if func.is_mutating))
    };
    match &item.kind {
        ItemKind::Struct(of) => types(&of.members),
        ItemKind::Enum(of) => types(&of.members),
        ItemKind::Extend(of) => types(&of.members),
        ItemKind::Trait(of) => of.funcs.iter().any(|func| func.is_mutating),
        ItemKind::Service(of) => instances(&of.members),
        ItemKind::Component(of) => instances(&of.members),
        ItemKind::Gesture(of) => instances(&of.members),
        ItemKind::Extern(of) => {
            let mut items = of.items.iter();
            items.any(|item| matches!(item, ExternItem::Func(func, _) if func.is_mutating))
        }
        _ => false,
    }
}

/// Where the type of an `extend` is declared.
enum Extended {
    /// In the same module, so the block matters only if the module does.
    Here,
    Of(FileId),
    Library,
}

struct Finder<'a> {
    project: &'a Project,
    paths: Map<(PackageId, &'a str), FileId>,
    found: Set<FileId>,
    /// Those whose declarations haven't been followed.
    open: Vec<FileId>,
}

impl Finder<'_> {
    fn add(&mut self, file: FileId) {
        if self.found.insert(file) {
            self.open.push(file);
        }
    }

    fn import(&mut self, from: FileId, import: &Import) {
        if let Some(file) = self.target(from, import) {
            self.add(file);
        }
    }

    /// The file that an import is about, as in [`crate::collect`].
    fn target(&self, from: FileId, import: &Import) -> Option<FileId> {
        let package = self.project.files[FileIx(from.0)].package;
        let path: Vec<&str> = import.path.iter().map(|p| p.name.as_str()).collect();
        let find = |package, path: &[&str]| self.paths.get(&(package, &*path.join("/"))).copied();
        find(package, &path).or_else(|| {
            let dependencies = &self.project.packages[package].dependencies;
            let first = path.first()?;
            let (_, on) = dependencies.iter().find(|(name, _)| name == first)?;
            find(*on, if path.len() == 1 { &path } else { &path[1..] })
        })
    }

    fn extended(&self, file: FileId, item: &Item) -> Extended {
        let ItemKind::Extend(extend) = &item.kind else {
            return Extended::Here;
        };
        let TypeKind::Named(path, _) = &extend.ty.kind else {
            return Extended::Library;
        };
        let Some(first) = path.parts.first() else {
            return Extended::Here;
        };
        let module = self.project.tree(file);
        for import in imports(module) {
            if binds(import, |name| name == first.name)
                && let Some(target) = self.target(file, import)
            {
                return Extended::Of(target);
            }
        }
        let mut items = module.items.iter();
        match items.any(|item| declares(item) == Some(first.name)) {
            true => Extended::Here,
            false => Extended::Library,
        }
    }

    /// Adds what the declarations of a file mention, without the code in them.
    fn follow(&mut self, file: FileId) {
        let parsed = self.project.parsed(file);
        if imports(&parsed.module).next().is_none() {
            return;
        }
        let mut code = Vec::new();
        for item in &parsed.module.items {
            code_of(item, &mut code);
        }
        let text = &self.project.sources.file(file).text;
        let mut names: Map<&str, ()> = Map::default();
        let mut code = code.into_iter().peekable();
        for token in &parsed.tokens {
            while code.next_if(|c| c.end <= token.span.start).is_some() {}
            let is_code = code.peek().is_some_and(|c| c.start <= token.span.start);
            if !is_code && token.kind.is_word() {
                let word = &text[token.span.start as usize..token.span.end as usize];
                names.insert(word, ());
            }
        }
        for import in imports(&parsed.module) {
            if binds(import, |name| names.contains_key(name.as_str())) {
                self.import(file, import);
            }
        }
    }
}

fn imports(module: &Module) -> impl Iterator<Item = &Import> {
    module.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Import(import) => Some(import),
        _ => None,
    })
}

/// Whether an import gives a module one of these names.
fn binds(import: &Import, is_wanted: impl Fn(Symbol) -> bool) -> bool {
    match &import.names {
        Some(names) => names
            .iter()
            .any(|one| is_wanted(one.alias.unwrap_or(one.name).name)),
        None => import.path.last().is_some_and(|last| is_wanted(last.name)),
    }
}

/// The name of a type that an item declares.
fn declares(item: &Item) -> Option<Symbol> {
    Some(match &item.kind {
        ItemKind::Struct(of) => of.name.name,
        ItemKind::Enum(of) => of.name.name,
        ItemKind::Alias(of) => of.name.name,
        ItemKind::Trait(of) => of.name.name,
        ItemKind::IntrinsicType(name, _) => name.name,
        _ => return None,
    })
}

/// Collects the parts of an item that say nothing about how others see it, in order.
fn code_of(item: &Item, out: &mut Vec<Span>) {
    match &item.kind {
        // Its names would seem to be used.
        ItemKind::Import(_) | ItemKind::Test(_) | ItemKind::Explore(_) | ItemKind::App(_) => {
            out.push(item.span);
        }
        ItemKind::Const(of) => constant(of, out),
        ItemKind::Func(of) => func(of, out),
        ItemKind::Struct(of) => type_members(&of.members, out),
        ItemKind::Enum(of) => type_members(&of.members, out),
        ItemKind::Extend(of) => type_members(&of.members, out),
        ItemKind::Trait(of) => of.funcs.iter().for_each(|f| func(f, out)),
        ItemKind::Component(of) => members(&of.members, false, out),
        ItemKind::Platform(of) => members(&of.members, false, out),
        ItemKind::Service(of) => members(&of.members, true, out),
        ItemKind::Gesture(of) => {
            out.extend(of.params.iter().filter_map(default));
            members(&of.members, false, out);
            let handlers = of.phases.iter().flat_map(|phase| &phase.handlers);
            out.extend(handlers.map(|handler| handler.span));
        }
        ItemKind::Layout(of) | ItemKind::Draw(of) => {
            out.extend(of.funcs.iter().map(|f| f.span));
        }
        ItemKind::Theme(of) => theme(&of.entries, out),
        ItemKind::Context(of) => out.push(of.default.span),
        ItemKind::Alias(_)
        | ItemKind::IntrinsicType(..)
        | ItemKind::Template(_)
        | ItemKind::Extern(_) => {}
        ItemKind::Kernel(of) => {
            let from = out.len();
            out.extend(of.params.iter().filter_map(default));
            let code = of.reference.iter();
            out.extend(
                code.chain(of.impls.iter().map(|(_, code)| code))
                    .map(span_of),
            );
            out.extend(of.verify.iter().chain(&of.keep).map(|e| e.span));
            // They can stand in any order.
            out[from..].sort_by_key(|span| span.start);
        }
    }
}

/// A value says what type it has, unless that is written.
fn constant(of: &Const, out: &mut Vec<Span>) {
    if of.ty.is_some() {
        out.push(of.value.span);
    }
}

fn func(of: &Func, out: &mut Vec<Span>) {
    out.extend(of.params.iter().filter_map(default));
    out.extend(of.body.as_ref().map(span_of));
}

fn span_of(code: &FuncBody) -> Span {
    match code {
        FuncBody::Block(block) => block.span,
        FuncBody::Expr(e) => e.span,
    }
}

fn default(param: &Param) -> Option<Span> {
    let default = param.default.as_ref()?;
    param.ty.is_some().then_some(default.span)
}

fn type_members(members: &[TypeMember], out: &mut Vec<Span>) {
    for member in members {
        match member {
            TypeMember::Const { decl: of, .. } => constant(of, out),
            TypeMember::Computed { value, .. } => out.extend(value.iter().map(|v| v.span)),
            TypeMember::Func(of) => func(of, out),
        }
    }
}

/// Of a component others see only the properties and events, of a service everything.
fn members(members: &[Member], is_service: bool, out: &mut Vec<Span>) {
    for member in members {
        match &member.kind {
            MemberKind::Property(param) => out.extend(default(param)),
            MemberKind::Event { .. } => {}
            MemberKind::State(of) | MemberKind::Computed { decl: of, .. } if is_service => {
                constant(of, out);
            }
            MemberKind::Open { .. } => {}
            MemberKind::Func(of) if is_service => func(of, out),
            _ => out.push(member.span),
        }
    }
}

fn theme(entries: &[ThemeEntry], out: &mut Vec<Span>) {
    for entry in entries {
        match entry {
            ThemeEntry::Group(_, entries) => theme(entries, out),
            ThemeEntry::Token(token) if token.ty.is_some() => out.push(token.value.span),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_sees_a_change() {
        let mut project = Project::new();
        let app = project.add_package("app", "src/");
        let whole = "export func twice(n: int) -> int = n + n\n";
        let row = project.add_file(app, "cards/row.mos", whole);
        let names = project.add_file(app, "a.mos", "import cards.row.{twice}\n");
        let module = project.add_file(app, "b.mos", "import cards.row\n");
        project.add_file(app, "row.mos", whole);
        project.add_file(app, "c.mos", "import row.{twice}\n");
        assert_eq!(importers(&project, &[row]), [names, module]);

        let before = project.clone();
        project.set_file(row, "export func twice(n: int) -> int = 2 * n\n");
        assert!(is_same_outside(&before, &project, row));
        for text in [
            "",
            "export func twice(n: float) -> int = n + n\n",
            "const few = 2\nexport func twice(n: int) -> int = n + n\n",
        ] {
            project.set_file(row, text);
            assert!(!is_same_outside(&before, &project, row), "{text}");
        }
        project.remove_file(row);
        assert!(!is_same_outside(&before, &project, row));
    }
}
