//! A package in as few words as possible.

use mosaic_base::json::Json;
use mosaic_base::{FileId, SourceMap, obj};
use mosaic_syntax::ast::{ItemKind, Module};

use crate::answer::Answer;
use crate::declarations::{Declaration, Kind, Part, PartKind, declarations, first_sentence};
use crate::report::count;
use crate::style::{Style, printable, width};
use crate::workspace::Workspace;

/// What the modules of a package declare.
#[derive(Clone, Debug)]
pub struct Outline<'a> {
    sources: &'a SourceMap,
    /// The name of the package.
    pub name: String,
    /// Its version, unless it is a single file.
    pub version: Option<String>,
    /// The packages that it uses, with their versions.
    pub dependencies: Vec<(String, String)>,
    /// Its modules that declare something, in the order of their paths.
    pub files: Vec<FileOutline>,
}

/// What a module declares.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileOutline {
    /// The file.
    pub file: FileId,
    /// The first sentence of its documentation.
    pub docs: String,
    /// What it declares, in the order of the source.
    pub declarations: Vec<Declaration>,
    /// How many tests it has.
    pub tests: usize,
}

/// The outline of the package that is open, or of one of its files.
pub fn outline(workspace: &Workspace, only: Option<FileId>) -> Outline<'_> {
    let sources = workspace.sources();
    let files = workspace
        .files()
        .filter(|file| only.is_none_or(|only| only == *file))
        .map(|file| file_outline(sources, file, &workspace.project().parsed(file).module))
        .filter(|file| !file.declarations.is_empty() || file.tests > 0);
    let others = workspace.loaded().packages.iter().skip(1);
    let version =
        |version: &Option<_>| version.map(|v: mosaic_check::package::Version| v.to_string());
    Outline {
        sources,
        name: workspace.name(),
        version: version(&workspace.package().version),
        dependencies: others
            .map(|p| (p.name.clone(), version(&p.version).unwrap_or_default()))
            .collect(),
        files: files.collect(),
    }
}

fn file_outline(sources: &SourceMap, file: FileId, module: &Module) -> FileOutline {
    let is_test = |item: &&_| matches!(item, ItemKind::Test(_));
    FileOutline {
        file,
        docs: first_sentence(module.docs.as_deref().unwrap_or_default()),
        declarations: declarations(sources, file, module),
        tests: module
            .items
            .iter()
            .map(|item| &item.kind)
            .filter(is_test)
            .count(),
    }
}

/// Parts that belong into the line of the declaration, because everybody who uses it needs them.
const IN_LINE: &[PartKind] = &[
    PartKind::Property,
    PartKind::Event,
    PartKind::Field,
    PartKind::Case,
    PartKind::Token,
];

/// `component Row(name: string, on click())`, and functions on lines of their own.
pub(crate) fn lines(declaration: &Declaration, indent: usize, style: Style) -> String {
    let mut out = " ".repeat(indent);
    let exported = if declaration.exported { "export " } else { "" };
    out.push_str(&style.dim(exported));
    out.push_str(&head(declaration, style));
    let (open, close) = match declaration.kind {
        Kind::Component | Kind::Gesture | Kind::Struct => ("(", ")"),
        _ => (" { ", " }"),
    };
    let parts: Vec<&Part> = declaration.parts_of(IN_LINE).collect();
    if !parts.is_empty() {
        let room = style.width.unwrap_or(100).max(60);
        let mut at = indent + exported.len() + width(&declaration.head) + open.len();
        out.push_str(open);
        for (i, part) in parts.iter().enumerate() {
            let is_last = i + 1 == parts.len();
            let mut text = part.text.clone();
            if !is_last {
                text.push(',');
            }
            let needed = width(&text) + if is_last { close.len() } else { 0 };
            if i > 0 {
                if at + 1 + needed > room {
                    out.push('\n');
                    out.push_str(&" ".repeat(indent + 4));
                    at = indent + 4;
                } else {
                    out.push(' ');
                    at += 1;
                }
            }
            at += needed;
            out.push_str(&printable(&text));
        }
        out.push_str(close);
    }
    out.push('\n');
    for part in &declaration.parts {
        if !IN_LINE.contains(&part.kind) {
            out.push_str(&" ".repeat(indent + 2));
            out.push_str(&printable(&part.text));
            out.push('\n');
        }
    }
    out
}

/// The first words of a declaration with its name in color.
pub(crate) fn head(declaration: &Declaration, style: Style) -> String {
    let head = &declaration.head;
    let name = head.find(&declaration.name).filter(|_| style.color);
    match name {
        Some(at) => {
            let end = at + declaration.name.len();
            format!(
                "{}{}{}",
                &head[..at],
                style.name(&head[at..end]),
                &head[end..]
            )
        }
        None => printable(head).into_owned(),
    }
}

impl Outline<'_> {
    /// The folder that all files are in, if it is somewhere else than here and its name would stand in front of each of them.
    fn far_folder(&self) -> Option<&str> {
        let files = self.files.iter();
        let mut paths = files.map(|file| self.sources.file(file.file).path.as_str());
        let first = paths.next()?;
        let is_far = first.starts_with("..") || std::path::Path::new(first).is_absolute();
        let mut folder = &first[..first.rfind('/').filter(|_| is_far)? + 1];
        for path in paths {
            while !path.starts_with(folder) {
                folder = &folder[..folder[..folder.len() - 1].rfind('/')? + 1];
            }
        }
        (self.files.len() > 1).then_some(folder)
    }
}

impl Answer for Outline<'_> {
    fn text(&self, style: Style) -> String {
        let mut out = style.bold(&printable(&self.name));
        if let Some(version) = &self.version {
            out.push(' ');
            out.push_str(version);
        }
        let folder = self.far_folder();
        let place = folder.map(|folder| format!(" in {}", printable(folder)));
        out.push_str(&format!(
            ", {}{}\n",
            count(self.files.len(), "file"),
            place.unwrap_or_default()
        ));
        if !self.dependencies.is_empty() {
            let names = self
                .dependencies
                .iter()
                .map(|(name, v)| format!("{name} {v}"));
            out.push_str(&format!("uses {}\n", names.collect::<Vec<_>>().join(", ")));
        }
        for file in &self.files {
            out.push('\n');
            let path = &self.sources.file(file.file).path;
            out.push_str(&printable(&path[folder.map_or(0, str::len)..]));
            if !file.docs.is_empty() {
                out.push_str(&style.dim(&format!("  {}", printable(&file.docs))));
            }
            out.push('\n');
            for declaration in &file.declarations {
                out.push_str(&lines(declaration, 2, style));
            }
            if file.tests > 0 {
                out.push_str(&format!("  {}\n", style.dim(&count(file.tests, "test"))));
            }
        }
        out
    }

    fn json(&self) -> Json {
        let files = self.files.iter().map(|file| {
            let declarations = file.declarations.iter().map(|d| {
                let mut json = d.json(self.sources);
                if let Json::Obj(fields) = &mut json {
                    // It is said once for all.
                    fields.retain(|(name, _)| name != "file");
                }
                json
            });
            let mut answer = obj! {
                "file" => self.sources.file(file.file).path.as_str(),
                "declarations" => Json::Arr(declarations.collect()),
                "tests" => file.tests,
            };
            if let Json::Obj(fields) = &mut answer
                && !file.docs.is_empty()
            {
                fields.insert(1, ("docs".into(), file.docs.as_str().into()));
            }
            answer
        });
        let dependencies = self.dependencies.iter();
        let dependencies =
            dependencies.map(|(n, v)| obj! { "name" => n.as_str(), "version" => v.as_str() });
        obj! {
            "ok" => true,
            "name" => self.name.as_str(),
            "version" => self.version.as_deref(),
            "dependencies" => Json::Arr(dependencies.collect()),
            "files" => Json::Arr(files.collect()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestFolder;

    #[test]
    fn a_small_package() {
        let folder = TestFolder::new(&[
            (
                "mosaic.toml",
                "name = \"small\"\nversion = \"1.2.3\"\n[dependencies]\nother = { path = \"other\" }\n",
            ),
            (
                "other/mosaic.toml",
                "name = \"other\"\nversion = \"0.1.0\"\n",
            ),
            ("other/src/x.mos", "export const x = 1\n"),
            ("src/empty.mos", "// nothing\n"),
            (
                "src/main.mos",
                "//! The start. More.\n\nexport component Row {\n  property name: string\n  property description: string = \"\"\n  \
                 property selected_index_of_the_list: int? = none\n  event click()\n  Text(name)\n}\n\nservice s {\n  func go() {}\n}\n\n\
                 test \"x\" {\n  expect true\n}\n",
            ),
        ]);
        let workspace = Workspace::open(folder.path()).unwrap();
        let outline = outline(&workspace, None);
        let path = &workspace.sources().file(outline.files[0].file).path;
        assert_eq!(
            outline.text(Style::default()),
            format!(
                "\
small 1.2.3, 1 file
uses other 0.1.0

{path}  The start.
  export component Row(name: string, description: string = \"\",
      selected_index_of_the_list: int? = none, on click())
  service s
    func go()
  1 test
"
            )
        );
        // A long path isn't repeated for each file.
        folder.write("src/parts/more.mos", "export const y = 1\n");
        folder.write("src/parting.mos", "export const z = 1\n");
        let far = Workspace::open(folder.path()).unwrap();
        let text = self::outline(&far, None).text(Style::default());
        assert!(text.contains("\nmain.mos  The start.\n"), "{text}");
        assert!(text.contains("\nparts/more.mos\n") && text.contains("\nparting.mos\n"));
        let place = path.strip_suffix("main.mos").unwrap();
        assert!(
            text.starts_with(&format!("small 1.2.3, 3 files in {place}\n")),
            "{text}"
        );
        let json = outline.json();
        assert_eq!(
            json.at("files.0.declarations.0.parts.0.name")
                .and_then(Json::as_str),
            Some("name")
        );
    }

    #[test]
    fn every_example_has_an_outline() {
        for example in ["counter.mos", "dashboard.mos", "mail", "chat.mos"] {
            let place = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
            let workspace = Workspace::open(&place.join(example)).unwrap();
            let outline = outline(&workspace, None);
            let text = outline.text(Style::default());
            assert!(text.contains("component"), "{text}");
            // It saves reading the files.
            let whole: usize = workspace
                .files()
                .map(|f| workspace.sources().file(f).text.len())
                .sum();
            assert!(
                text.len() * 3 < whole,
                "{example}: {} of {whole}\n{text}",
                text.len()
            );
        }
    }
}
