//! Collects the files of packages that a page needs. They stay as they are, except for the addresses that they import from: browsers don't know
//! `node_modules`.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use super::imports::{MODE, imports};
use super::package::{Finder, Place, inside, join, read};
use crate::problem::Problem;

/// The packages, their licenses, and what was changed in them, as many licenses want it to be said.
const LIST: &str = "packages/licenses.txt";

/// How many files a program can take along.
const MOST: usize = 10_000;

/// What Node has and browsers don't.
const NODE: &[&str] = &[
    "assert",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "dns",
    "events",
    "fs",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "repl",
    "stream",
    "string_decoder",
    "timers",
    "tls",
    "tty",
    "url",
    "util",
    "v8",
    "vm",
    "worker_threads",
    "zlib",
];

/// Something that a module of a program imports.
#[derive(Clone, Copy, Debug)]
pub struct Import<'i> {
    /// `marked`, `chart.js/auto`, or `./slider.js` for a file, relative to the module.
    pub name: &'i str,
    /// The folder of the module.
    pub folder: &'i Path,
    /// The package that the module is in.
    pub owner: Owner<'i>,
}

/// A package of Mosaic. No file outside of its folder is taken along for it, except for packages from npm.
#[derive(Clone, Copy, Debug)]
pub struct Owner<'o> {
    /// Its name.
    pub name: &'o str,
    /// Its version, or an empty text.
    pub version: &'o str,
    /// The folder with its `mosaic.toml`.
    pub folder: &'o Path,
}

/// The files that scripts need.
#[derive(Clone, Debug, Default)]
pub struct Shipped {
    /// Paths with `/`, and what is in the files.
    pub files: Vec<(String, Vec<u8>)>,
    /// The path of the file for each import, in the same order.
    pub entries: Vec<String>,
    /// The packages that came along, with their versions.
    pub packages: Vec<(String, String)>,
    /// What may not work, one sentence each.
    pub notes: Vec<String>,
}

/// Finds everything that a page needs for these imports. Files of the project are in `scripts`, and packages get a folder in `packages`,
/// those of Mosaic and those from npm.
///
/// # Errors
/// When something isn't there, or isn't made for browsers.
pub fn ship_js(imports: &[Import<'_>], project: &Path) -> Result<Shipped, Problem> {
    let missing = || Problem::new(format!("`{}` isn't there", project.display()));
    let root = fs::canonicalize(project).map_err(|_| missing())?;
    let mut ship = Ship {
        finder: Finder::default(),
        owners: HashMap::new(),
        folders: HashMap::from([(root.clone(), "scripts".to_owned())]),
        taken: HashSet::new(),
        paths: HashMap::new(),
        waiting: Vec::new(),
        changed: Vec::new(),
        out: Shipped::default(),
    };
    let page = Place {
        path: root.join("page.js"),
        root,
    };
    for import in imports {
        let place = ship.first(import, &page)?;
        let path = ship.path(place);
        ship.out.entries.push(path);
    }
    while let Some((place, path)) = ship.waiting.pop() {
        if ship.out.files.len() >= MOST {
            return Err(Problem::new(format!(
                "the packages have more than {MOST} files"
            )));
        }
        ship.file(&place, path)?;
    }
    if let Some(list) = ship.list() {
        ship.out.files.push((LIST.to_owned(), list.into_bytes()));
    }
    ship.out.files.sort();
    ship.out.packages.sort();
    ship.out.notes.sort();
    Ok(ship.out)
}

/// Gives the imports of a script other addresses. Those that `address` doesn't know stay.
pub fn with_addresses(text: &str, mut address: impl FnMut(&str) -> Option<String>) -> String {
    let imports = imports(text).imports.into_iter();
    let new = imports.filter_map(|import| Some((import.at, address(&import.name)?)));
    with_texts(text, new)
}

/// Puts texts in quotes into the places of others, which come in their order.
fn with_texts(text: &str, new: impl Iterator<Item = (Range<usize>, String)>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, new) in new {
        out.push_str(&text[from..at.start]);
        _ = write!(out, "\"{new}\"");
        from = at.end;
    }
    out.push_str(&text[from..]);
    out
}

struct Ship {
    finder: Finder,
    /// The packages of Mosaic that have asked for something, with their names and versions.
    owners: HashMap<PathBuf, (String, String)>,
    /// The folder in the result for each package.
    folders: HashMap<PathBuf, String>,
    taken: HashSet<String>,
    /// The path in the result for each file.
    paths: HashMap<PathBuf, String>,
    waiting: Vec<(Place, String)>,
    /// Files that aren't as their authors gave them.
    changed: Vec<String>,
    out: Shipped,
}

impl Ship {
    /// What a module of the program imports. `page` is in the folder of the project.
    fn first(&mut self, import: &Import<'_>, page: &Place) -> Result<Place, Problem> {
        let Import {
            name,
            folder,
            owner,
        } = import;
        let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let module = Place {
            path: real(folder).join("module.js"),
            root: real(owner.folder),
        };
        let about = (owner.name.to_owned(), owner.version.to_owned());
        self.owners.insert(module.root.clone(), about);
        let found = self.resolve(&module, name);
        if !name.starts_with('.') {
            // Whoever uses a package has installed what it needs.
            return found.or_else(|_| self.resolve(page, name));
        }
        found.map_err(|problem| {
            let problem = problem.hint(format!(
                "It is looked for beside the module that names it, in `{}`.",
                folder.display()
            ));
            let at_top = Place {
                path: module.root.join("module.js"),
                root: module.root.clone(),
            };
            let below = module.path.parent().unwrap_or(&module.root);
            match below.strip_prefix(&module.root) {
                Ok(below) if self.finder.code_of(&at_top, name).is_some() => {
                    let up = "../".repeat(below.iter().count());
                    let rest = name.trim_start_matches("./");
                    problem.hint(format!("There is one further up: `./{up}{rest}`."))
                }
                _ => problem,
            }
        })
    }

    /// The name and the version of the package in a folder.
    fn about(&self, root: &Path) -> (String, String) {
        let own = self.owners.get(root).cloned();
        own.unwrap_or_else(|| self.finder.about(root))
    }

    fn resolve(&self, from: &Place, name: &str) -> Result<Place, Problem> {
        let bare = name.strip_prefix("node:").unwrap_or(name);
        let found = self.finder.code_of(from, name);
        if let Some(place) = found.filter(|_| bare == name) {
            return Ok(place);
        }
        let first = bare.split('/').next().unwrap_or(bare);
        if bare != name || NODE.contains(&first) {
            return Err(Problem::new(format!(
                "`{name}` is a part of Node, which browsers don't have"
            )));
        }
        let problem = Problem::new(format!("`{name}` isn't there"));
        Err(if name.starts_with(['.', '#']) {
            problem
        } else {
            let package = match name.strip_prefix('@') {
                Some(_) => name.splitn(3, '/').take(2).collect::<Vec<_>>().join("/"),
                None => first.to_owned(),
            };
            problem
                .hint(format!("Install it in the project: `npm install {package}`."))
                .hint("It is looked for in `node_modules` of the project's folder and of those above it.")
        })
    }

    /// Where a file is in the result. It is taken along the first time.
    fn path(&mut self, place: Place) -> String {
        if let Some(path) = self.paths.get(&place.path) {
            return path.clone();
        }
        let folder = self.folder(&place.root);
        let below = place.path.strip_prefix(&place.root).unwrap_or(&place.path);
        let below: Vec<_> = below.iter().map(|part| part.to_string_lossy()).collect();
        let path = format!("{folder}/{}", below.join("/"));
        self.paths.insert(place.path.clone(), path.clone());
        self.waiting.push((place, path.clone()));
        path
    }

    fn folder(&mut self, root: &Path) -> String {
        if let Some(folder) = self.folders.get(root) {
            return folder.clone();
        }
        let (name, version) = self.about(root);
        // Two versions of a package can be there.
        let mut folder = format!("packages/{name}");
        let mut number = 1;
        while !self.taken.insert(folder.clone()) {
            number += 1;
            folder = format!("packages/{name}-{number}");
        }
        // Who gives a package to others also gives its license.
        let entries = fs::read_dir(root).into_iter().flatten().flatten();
        for entry in entries {
            let file = entry.file_name().to_string_lossy().into_owned();
            let upper = file.to_uppercase();
            let is_license = ["LICENSE", "LICENCE", "COPYING", "NOTICE"];
            if is_license.iter().any(|begin| upper.starts_with(begin))
                && let Some(text) = inside(root, &file).and_then(|place| read(&place.path))
            {
                self.out
                    .files
                    .push((format!("{folder}/{file}"), text.into_bytes()));
            }
        }
        self.out.packages.push((name, version));
        self.folders.insert(root.to_owned(), folder.clone());
        folder
    }

    /// What people read about the packages in the result.
    fn list(&self) -> Option<String> {
        let mut folders: Vec<_> = self
            .folders
            .iter()
            .filter(|(_, folder)| *folder != "scripts")
            .collect();
        folders.sort_by_key(|(_, folder)| *folder);
        let mut out = String::from("What others have written, and is a part of this page.\n");
        for (root, folder) in &folders {
            let (name, version) = self.about(root);
            _ = writeln!(out, "\n{}", format!("{name} {version}").trim_end());
            let own = |path: &&str| {
                path.strip_prefix(&***folder)
                    .is_some_and(|rest| rest.starts_with('/'))
            };
            let files = self.out.files.iter().map(|(path, _)| &**path).filter(own);
            let is_license = |path: &&str| {
                !path.ends_with(".js") && !path.ends_with(".mjs") && !path.ends_with(".json")
            };
            for path in files.filter(is_license) {
                _ = writeln!(out, "  License: {path}");
            }
            for path in self.changed.iter().map(|path| &**path).filter(own) {
                _ = writeln!(out, "  Changed: {path}");
            }
        }
        out.push_str(
            "\nIn files that were changed, imports have the addresses of this page, and `process.env.NODE_ENV` is \"production\".\n",
        );
        (!folders.is_empty()).then_some(out)
    }

    fn file(&mut self, place: &Place, path: String) -> Result<(), Problem> {
        let text = read(&place.path)
            .ok_or_else(|| Problem::new(format!("`{}` can't be read", place.path.display())))?;
        let end = path.rsplit('.').next().unwrap_or("");
        match end {
            "js" | "mjs" => {}
            "json" => {
                self.out.files.push((path, text.into_bytes()));
                return Ok(());
            }
            "cjs" => return Err(old(&path)),
            _ => {
                return Err(Problem::new(format!(
                    "`{path}` is no script, and browsers can't import others"
                )));
            }
        }
        let found = imports(&text);
        let is_module = found.is_module;
        let is_old = ["module.exports", "exports.", "require("];
        if !is_module && !place.is_module() && is_old.iter().any(|it| text.contains(it)) {
            return Err(old(&path));
        }
        // A page is for the people who use it, not for those who look for mistakes in the package.
        let has_others = text.matches("process.env").count() > text.matches(MODE).count();
        if has_others && !text.contains("typeof process") {
            self.out.notes.push(format!(
                "`{path}` asks for `process.env`, which browsers don't have, so it can fail."
            ));
        }
        let mut addresses = HashMap::new();
        for import in &found.imports {
            let name = import.name.clone();
            let is_address = name.starts_with('/')
                || name.split_once(':').is_some_and(|(kind, _)| kind != "node");
            if is_address || addresses.contains_key(&name) {
                continue;
            }
            match self.resolve(place, &name) {
                Ok(to) => {
                    let to = self.path(to);
                    addresses.insert(name, address(&path, &to));
                }
                Err(problem) if import.is_late => self.out.notes.push(format!(
                    "`{path}` may load `{name}`, which won't work: {problem}."
                )),
                Err(problem) => return Err(problem.hint(format!("`{path}` needs it."))),
            }
        }
        let imports = found.imports.into_iter();
        let mut new: Vec<_> = imports
            .filter_map(|import| Some((import.at, addresses.get(&import.name)?.clone())))
            .collect();
        let modes = found.modes.into_iter();
        new.extend(modes.map(|at| (at, "production".to_owned())));
        new.sort_by_key(|(at, _)| at.start);
        let changed = with_texts(&text, new.into_iter());
        if changed != text {
            self.changed.push(path.clone());
        }
        self.out.files.push((path, changed.into_bytes()));
        Ok(())
    }
}

fn old(path: &str) -> Problem {
    Problem::new(format!(
        "`{path}` is written for `require` of Node, and browsers only load modules"
    ))
    .hint("Many packages have a newer version, or another entry, with `import` and `export`.")
}

/// The address of a file, as seen from another one: `../../b/b.js`
pub fn address(from: &str, to: &str) -> String {
    let from: Vec<&str> = from.split('/').collect();
    let to: Vec<&str> = to.split('/').collect();
    let folders = from.len() - 1;
    let same = from[..folders].iter().zip(&to[..to.len() - 1]);
    let same = same.take_while(|(a, b)| a == b).count();
    let mut out = match folders - same {
        0 => "./".to_owned(),
        up => "../".repeat(up),
    };
    for c in to[same..].join("/").chars() {
        match c {
            ' ' | '"' | '#' | '%' | '?' | '\\' | '\'' => {
                out.push_str(&format!("%{:02X}", c as u32))
            }
            _ => out.push(c),
        }
    }
    out
}

/// The path that `browser` in an older `package.json` names instead of another one.
pub(super) fn for_browsers(json: &mosaic_base::json::Json, path: &str) -> Option<String> {
    let all = json.get("browser")?;
    let without = path.strip_suffix(".js").unwrap_or(path);
    let names = [format!("./{path}"), path.to_owned(), format!("./{without}")];
    names
        .iter()
        .find_map(|name| join("", all.get(name)?.as_str()?))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::{env, fs, process};

    use super::{Import, Owner, Problem, Shipped, address};

    struct Project(PathBuf);

    impl Project {
        fn new(name: &str, files: &[(&str, &str)]) -> Self {
            let folder = env::temp_dir().join(format!("mosaic-ship-{}-{name}", process::id()));
            for (path, text) in files {
                let path = folder.join(path);
                fs::create_dir_all(path.parent().expect("a folder")).expect("room");
                fs::write(path, text).expect("room");
            }
            Self(folder)
        }

        /// What a module needs that is in the folder of the project.
        fn ship(&self, names: &[&str]) -> Result<Shipped, Problem> {
            let imports: Vec<_> = names.iter().map(|name| self.import(name, "", "")).collect();
            super::ship_js(&imports, &self.0)
        }

        /// An import of a module in a folder. `owner` is the folder of its package, and the name of it.
        fn import<'i>(&self, name: &'i str, folder: &str, owner: &'i str) -> Import<'i> {
            let place =
                |below: &str| -> &'static Path { Box::leak(self.0.join(below).into_boxed_path()) };
            Import {
                name,
                folder: place(folder),
                owner: Owner {
                    name: owner,
                    version: "1.0.0",
                    folder: place(owner),
                },
            }
        }

        fn wrong(&self, name: &str) -> String {
            self.ship(&[name]).expect_err(name).to_string()
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    fn text<'s>(shipped: &'s Shipped, path: &str) -> &'s str {
        let found = shipped.files.iter().find(|(it, _)| it == path);
        let names = || shipped.files.iter().map(|(it, _)| it).collect::<Vec<_>>();
        let (_, bytes) = found.unwrap_or_else(|| panic!("no {path} in {:?}", names()));
        std::str::from_utf8(bytes).expect("a text")
    }

    #[test]
    fn everything_that_a_page_needs() {
        let project = Project::new(
            "all",
            &[
                ("scripts.js", ""),
                (
                    "a.js",
                    "import x from './lib/b'; import { y } from 'one'; export { x, y }; // from 'one'",
                ),
                ("lib/b.js", "export default 1"),
                (
                    "node_modules/one/package.json",
                    r##"{"name":"one","version":"1.2.0","type":"module","exports":{".":{"node":"./node.js","browser":"./page.js"},"./*":"./more/*.js"},"imports":{"#own":"./own.js"}}"##,
                ),
                ("node_modules/one/LICENSE", "MIT"),
                (
                    "node_modules/one/page.js",
                    "import '#own'; export { y } from '@s/two'; import('three'); import('https://a.b/c.js')",
                ),
                ("node_modules/one/own.js", "import 'one/x'"),
                (
                    "node_modules/one/more/x.js",
                    "import two from 'two'; if (process.env.NODE_ENV !== 'production') two('process.env.NODE_ENV')",
                ),
                ("node_modules/one/unused.js", ""),
                (
                    "node_modules/one/node_modules/two/package.json",
                    r#"{"name":"two","version":"1.0.0","module":"m.js","browser":{"./m.js":"./for page.js"}}"#,
                ),
                ("node_modules/one/node_modules/two/m.js", ""),
                (
                    "node_modules/one/node_modules/two/for page.js",
                    "export default 2",
                ),
                (
                    "node_modules/@s/two/package.json",
                    r#"{"name":"@s/two","version":"2.0.0","main":"i.mjs"}"#,
                ),
                ("node_modules/@s/two/i.mjs", "export { y } from 'two'"),
                (
                    "node_modules/two/package.json",
                    r#"{"name":"two","version":"3.0.0","type":"module"}"#,
                ),
                ("node_modules/two/index.js", "export const y = 3"),
            ],
        );
        let shipped = project.ship(&["./a.js", "one"]).expect("all is there");
        assert_eq!(shipped.entries, ["scripts/a.js", "packages/one/page.js"]);
        let right = "import x from \"./lib/b.js\"; import { y } from \"../packages/one/page.js\"; export { x, y }; // from 'one'";
        assert_eq!(text(&shipped, "scripts/a.js"), right);
        let right = "import \"./own.js\"; export { y } from \"../@s/two/i.mjs\"; import('three'); import('https://a.b/c.js')";
        assert_eq!(text(&shipped, "packages/one/page.js"), right);
        assert_eq!(text(&shipped, "packages/one/LICENSE"), "MIT");
        let paths: Vec<&str> = shipped.files.iter().map(|(path, _)| &**path).collect();
        assert!(
            !paths
                .iter()
                .any(|path| path.contains("unused") || path.ends_with("m.js")),
            "{paths:?}"
        );
        // Both versions of `two`, each for the one that asked for it.
        let versions = shipped.packages.iter().filter(|(name, _)| name == "two");
        assert_eq!(versions.count(), 2);
        let two = text(&shipped, "packages/one/more/x.js");
        assert!(
            two.ends_with(
                "/for%20page.js\"; if (\"production\" !== 'production') two('process.env.NODE_ENV')"
            ),
            "{two}"
        );
        let list = text(&shipped, "packages/licenses.txt");
        assert!(
            list.contains("\none 1.2.0\n  License: packages/one/LICENSE\n  Changed: packages/one/"),
            "{list}"
        );
        assert!(
            shipped.notes[0].contains("may load `three`"),
            "{:?}",
            shipped.notes
        );
    }

    #[test]
    fn scripts_of_other_packages() {
        let project = Project::new(
            "owners",
            &[
                ("src/map.js", "export default 'app'"),
                ("kit/src/views/map.js", "import '../shared'; import 'one'"),
                ("kit/src/shared.js", ""),
                ("kit/top.js", ""),
                ("kit/LICENSE", "MIT"),
                ("outside.js", ""),
                (
                    "node_modules/one/package.json",
                    r#"{"name":"one","version":"1.2.0","module":"m.js"}"#,
                ),
                ("node_modules/one/m.js", ""),
                (
                    "node_modules/kit/package.json",
                    r#"{"name":"kit","version":"3.0.0","module":"m.js"}"#,
                ),
                ("node_modules/kit/m.js", ""),
            ],
        );
        let of_kit = |name| project.import(name, "kit/src/views", "kit");
        // The same name twice, and a package from npm that is called like one of Mosaic.
        let imports = [
            project.import("./map.js", "src", ""),
            of_kit("./map.js"),
            of_kit("./../../top.js"),
            of_kit("one"),
            project.import("kit", "src", ""),
        ];
        let shipped = super::ship_js(&imports, &project.0).expect("all is there");
        let right = [
            "scripts/src/map.js",
            "packages/kit/src/views/map.js",
            "packages/kit/top.js",
            "packages/one/m.js",
            "packages/kit-2/m.js",
        ];
        assert_eq!(shipped.entries, right);
        let map = text(&shipped, "packages/kit/src/views/map.js");
        assert_eq!(map, "import \"../shared.js\"; import \"../../../one/m.js\"");
        assert_eq!(text(&shipped, "packages/kit/LICENSE"), "MIT");
        let list = text(&shipped, "packages/licenses.txt");
        assert!(
            list.contains("\nkit 1.0.0\n  License: packages/kit/LICENSE\n"),
            "{list}"
        );

        let wrong = |name| {
            super::ship_js(&[of_kit(name)], &project.0)
                .expect_err(name)
                .to_string()
        };
        let said = wrong("./top.js");
        assert!(said.contains("beside the module"), "{said}");
        assert!(said.contains("further up: `./../../top.js`"), "{said}");
        // Not the file of the project, and nothing outside of the package.
        assert!(!wrong("./outside.js").contains("further up"));
        assert!(wrong("./../../../outside.js").contains("isn't there"));
    }

    #[test]
    fn what_is_not_for_browsers() {
        let project = Project::new(
            "not",
            &[
                ("node_modules/old/package.json", r#"{"name":"old"}"#),
                (
                    "node_modules/old/index.js",
                    "module.exports = require('fs')",
                ),
                (
                    "node_modules/node/package.json",
                    r#"{"name":"node","module":"m.js"}"#,
                ),
                (
                    "node_modules/node/m.js",
                    "import fs from 'node:fs'; export default process.env.A",
                ),
                (
                    "node_modules/styled/package.json",
                    r#"{"name":"styled","module":"m.js"}"#,
                ),
                ("node_modules/styled/m.js", "import './a.css'"),
                ("node_modules/styled/a.css", ""),
                (
                    "node_modules/out/package.json",
                    r#"{"name":"out","module":"../../secret.js"}"#,
                ),
                ("secret.js", "export default 1"),
            ],
        );
        assert!(project.wrong("old").contains("written for `require`"));
        assert!(
            project
                .wrong("node")
                .contains("`node:fs` is a part of Node")
        );
        assert!(project.wrong("styled").contains("a.css` is no script"));
        assert!(project.wrong("out").contains("`out` isn't there"));
        assert!(project.wrong("./../x.js").contains("isn't there"));
        assert!(project.wrong("@a/b/c").contains("npm install @a/b`"));
        assert!(super::ship_js(&[], Path::new("/nowhere at all")).is_err());
    }

    #[test]
    fn addresses() {
        assert_eq!(address("app.js", "packages/a/b.js"), "./packages/a/b.js");
        assert_eq!(address("a/b/c.js", "a/d.js"), "../d.js");
        assert_eq!(address("a/b.js", "a/b.js"), "./b.js");
        assert_eq!(address("a/b.js", "c/#1.js"), "../c/%231.js");
    }
}
