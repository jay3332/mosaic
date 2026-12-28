//! What the modules of a program import that isn't Mosaic: files beside them, and packages from npm.
//!
//! Each module means its own files. Two packages can both have a `./map.js`, so the program gets another name for the second one before its
//! script is made, and that name is an address afterwards.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use mosaic_base::Span;
use mosaic_bind::{Import, Owner, Problem, Shipped};
use mosaic_ir::{CompKind, Program};

use crate::workspace::Workspace;

/// What a program imports, by the names that are unique in it.
pub struct Imports<'w> {
    workspace: &'w Workspace,
    all: HashMap<String, Asked>,
}

/// An import, and who wrote it.
struct Asked {
    name: String,
    /// Where a file is looked for: in the folder of the module. For packages from npm it is the folder of the package.
    folder: PathBuf,
    package: Package,
}

struct Package {
    name: String,
    version: String,
    folder: PathBuf,
}

impl<'w> Imports<'w> {
    /// Finds all imports of a program. Those that mean different files have different names in it from now on.
    pub fn of(program: &mut Program, workspace: &'w Workspace) -> Self {
        let mut imports = Self {
            workspace,
            all: HashMap::new(),
        };
        for library in program.externs.iter_mut() {
            if library.lang.as_str() == "js" {
                library.source = imports.add(&library.source, library.span);
            }
        }
        for comp in program.comps.iter_mut() {
            let CompKind::Platform(impls) = &mut comp.kind else {
                continue;
            };
            for (_, text) in impls.iter_mut().filter(|(on, _)| on.as_str() == "web") {
                let (source, class) = mosaic_js::class_of(text);
                let class = class.map_or_else(String::new, |class| format!(".{class}"));
                *text = imports.add(source, comp.span) + &class;
            }
        }
        imports
    }

    /// The name that an import has in the program.
    fn add(&mut self, name: &str, span: Span) -> String {
        if is_address(name) {
            return name.to_owned();
        }
        let asked = self.asked(name, span);
        for count in 1.. {
            // No name of a package or a file that can be imported has a `#` in it.
            let key = match count {
                1 => name.to_owned(),
                _ => format!("{name}#{count}"),
            };
            match self.all.get(&key) {
                Some(known) if known.folder != asked.folder => {}
                Some(_) => return key,
                None => {
                    self.all.insert(key.clone(), asked);
                    return key;
                }
            }
        }
        unreachable!("there are more numbers than imports")
    }

    fn asked(&self, name: &str, span: Span) -> Asked {
        let app = self.workspace.package();
        let module = self.workspace.place(span.file).and_then(Path::parent);
        let package = match (self.workspace.package_of(span.file), module) {
            // In a folder that belongs to no package, there is only the folder.
            (None, Some(folder)) => Package {
                name: (folder.file_name().unwrap_or_default())
                    .to_string_lossy()
                    .into_owned(),
                version: String::new(),
                folder: folder.to_owned(),
            },
            // The standard library is nowhere, and what it needs is in the project.
            (found, _) => {
                let found = found.unwrap_or(app);
                Package {
                    name: found.name.clone(),
                    version: (found.version.as_ref()).map_or_else(String::new, ToString::to_string),
                    folder: found.folder.clone(),
                }
            }
        };
        let folder = match module {
            Some(module) if name.starts_with('.') => module,
            _ => &package.folder,
        };
        Asked {
            name: name.to_owned(),
            folder: folder.to_owned(),
            package,
        }
    }

    /// Collects the files for the imports that are left in the finished script, and the path of the file for each of them.
    pub fn ship<'n>(
        &self,
        left: impl Iterator<Item = &'n str>,
    ) -> Result<(Shipped, HashMap<&'n str, String>), Problem> {
        let left = left.filter_map(|key| Some((key, self.all.get(key)?)));
        let (keys, asked): (Vec<_>, Vec<_>) = left.unzip();
        let imports = asked.into_iter().map(|asked| Import {
            name: &asked.name,
            folder: &asked.folder,
            owner: Owner {
                name: &asked.package.name,
                version: &asked.package.version,
                folder: &asked.package.folder,
            },
        });
        let imports: Vec<_> = imports.collect();
        let shipped = mosaic_bind::ship_js(&imports, &self.workspace.package().folder)?;
        let paths = keys.into_iter().zip(shipped.entries.iter().cloned());
        let paths = paths.collect();
        Ok((shipped, paths))
    }
}

/// Whether the browser finds something itself.
fn is_address(name: &str) -> bool {
    ["https://", "http://", "/"]
        .iter()
        .any(|begin| name.starts_with(begin))
}
