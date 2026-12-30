//! What a package offers to programs in other languages.

use mosaic_base::Symbol;
use mosaic_ir::{CompId, CompKind, FuncId, ViewKind};
use mosaic_syntax::ast::ItemKind;

use crate::checker::Checked;
use crate::project::{FileIx, Project};

/// The exported components and functions of a package that `mosaic build --lib` can make something of, in the order of the files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exports {
    /// Components without type parameters. Things in space aren't among them, because they stand only in a scene.
    pub components: Vec<CompId>,
    /// Functions outside of types, without type parameters and services, that don't wait.
    pub functions: Vec<FuncId>,
    /// The names of all others: with type parameters, `async`, with services, and components that aren't views.
    pub others: Vec<Symbol>,
}

/// Finds what the package that is built exports.
///
/// ```
/// let text = "export component Hello { Text(\"Hi\") }\nexport func twice(n: int) -> int = n * 2\nfunc own() -> int = 1\n";
/// let project = mosaic_check::Project::single("hello.mos", text);
/// let checked = mosaic_check::check(&project);
/// let exports = mosaic_check::exports(&project, &checked);
/// assert_eq!((exports.components.len(), exports.functions.len()), (1, 1));
/// ```
pub fn exports(project: &Project, checked: &Checked) -> Exports {
    let (program, root) = (&checked.program, project.root());
    let mut found = Exports::default();
    let files = project.files();
    for file in files.filter(|file| Some(project.files[FileIx(file.0)].package) == root) {
        for item in project
            .parsed(file)
            .module
            .items
            .iter()
            .filter(|item| item.exported)
        {
            match &item.kind {
                ItemKind::Component(ast) if ast.generics.is_empty() => {
                    let mut comps = program.comps.iter_enumerated();
                    let comp = comps.find(|(_, comp)| {
                        comp.span == ast.name.span
                            && matches!(comp.kind, CompKind::View)
                            && comp.shows == ViewKind::Flat
                    });
                    match comp {
                        Some((id, _)) => found.components.push(id),
                        None => found.others.push(ast.name.name),
                    }
                }
                ItemKind::Func(ast)
                    if ast.generics.is_empty() && !ast.is_async && ast.needs.is_empty() =>
                {
                    let mut funcs = program.funcs.iter_enumerated();
                    let func = funcs.find(|(_, func)| {
                        func.span == ast.name.span && func.owner.is_none() && func.needs.is_empty()
                    });
                    match func {
                        Some((id, _)) => found.functions.push(id),
                        None => found.others.push(ast.name.name),
                    }
                }
                ItemKind::Component(ast) => found.others.push(ast.name.name),
                ItemKind::Func(ast) => found.others.push(ast.name.name),
                _ => {}
            }
        }
    }
    found
}
