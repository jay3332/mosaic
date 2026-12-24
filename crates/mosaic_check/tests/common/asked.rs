//! Questions about a checked project, as an editor has them.

use mosaic_base::FileId;
use mosaic_check::{Checked, DefinitionId, DefinitionKind, Project};
use mosaic_ir::print;

use super::{check_all, project};

/// A checked project without mistakes.
pub struct Asked {
    pub project: Project,
    pub checked: Checked,
}

impl Asked {
    pub fn of(text: &str) -> Self {
        let project = project(text);
        let checked = check_all(&project);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        Self { project, checked }
    }

    pub fn file(&self, name: &str) -> FileId {
        self.project
            .find(&format!("example/{name}"))
            .expect("the file")
    }

    /// The place of `word` in `around`, which is in the file once.
    pub fn at(&self, name: &str, around: &str, word: &str) -> (FileId, u32) {
        let file = self.file(name);
        let text = &self.project.sources().file(file).text;
        assert_eq!(text.matches(around).count(), 1, "{around}");
        let start = text.find(around).unwrap() + around.find(word).expect("the word");
        (file, start as u32)
    }

    pub fn definition(&self, name: &str, around: &str, word: &str) -> DefinitionId {
        let (file, offset) = self.at(name, around, word);
        let found = self.checked.index.definition_at(file, offset);
        found.unwrap_or_else(|| panic!("nothing is defined at `{word}` in `{around}`"))
    }

    /// Kind, signature and the line of the declaration.
    pub fn declared(
        &self,
        name: &str,
        around: &str,
        word: &str,
    ) -> (DefinitionKind, String, String) {
        let id = self.definition(name, around, word);
        let index = &self.checked.index;
        let d = &index.definitions[id];
        let file = self.project.sources().file(d.span.file);
        let line = file.line_col(d.span.start).line;
        let path = file.path.rsplit('/').next().unwrap();
        (
            d.kind,
            index.signature(&self.checked.program, id),
            format!("{path}:{line}"),
        )
    }

    pub fn ty(&self, around: &str, word: &str) -> String {
        let (file, offset) = self.at("main.mos", around, word);
        let (_, ty) = self
            .checked
            .index
            .type_at(file, offset)
            .expect("an expression");
        print::ty(&self.checked.program, ty)
    }

    /// The arguments in `around` that have no name, each with the signature of what it is for.
    pub fn arguments(&self, around: &str) -> Vec<String> {
        let (file, start) = self.at("main.mos", around, around);
        let index = &self.checked.index;
        let text = &self.project.sources().file(file).text;
        let inside = |s: &mosaic_base::Span| {
            s.file == file && start <= s.start && s.end as usize <= start as usize + around.len()
        };
        let found = index.arguments.iter().filter(|(s, _)| inside(s));
        found
            .map(|(s, id)| {
                let value = &text[s.start as usize..s.end as usize];
                format!(
                    "{value} for {}",
                    index.signature(&self.checked.program, *id)
                )
            })
            .collect()
    }
}
