//! Reading only the icons that a program may use, for [`crate::check_for`]. All of them are half of the library's text.
//!
//! An icon is left out if its name stands nowhere in the program, not even in a comment, and the library doesn't use it
//! either. So whoever looks for a name that is written somewhere finds the same as in the whole file. Only what goes
//! through all names can tell the difference, which is a suggestion for a wrong one: see [`Checker::member_names`]. Then the
//! check starts again with all icons.

use mosaic_base::FileId;
use mosaic_syntax::Parsed;

use crate::checker::Checker;
use crate::hash::Set;
use crate::project::Project;

/// Icons that have the name of anything in the rest of the library, among them all that it uses.
static OF_STD: &[&str] = include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The files with icons, with those that the program may use.
pub(crate) fn used_icons(project: &Project) -> Vec<(FileId, Parsed)> {
    let text = |file| &*project.sources.file(file).text;
    let mut words: Set<&str> = OF_STD.iter().copied().collect();
    for file in project.files().filter(|file| !project.is_std(*file)) {
        // The module with all icons names each of them.
        if text(file).contains("std.icons") {
            return Vec::new();
        }
        let is_other = |c: char| !c.is_ascii_alphanumeric() && c != '_';
        words.extend(text(file).split(is_other));
    }
    let files = project.files().filter(|file| project.has_icons(*file));
    let parsed = files.map(|file| {
        let less = with_only(text(file), |name| words.contains(name));
        (file, mosaic_syntax::parse(file, &less))
    });
    parsed.collect()
}

/// A text without the other icons, and without the words that describe one. Everything else stands where it stood, because
/// one comment takes their place. The parser skips that faster than spaces.
fn with_only(text: &str, is_wanted: impl Fn(&str) -> bool) -> String {
    let mut less = vec![b'/'; text.len()];
    let (mut start, mut is_kept) = (0, true);
    for line in text.split_inclusive('\n') {
        // An icon is a `const` in the block of an `extend`, and can have more lines.
        if let Some(icon) = line.strip_prefix("  const ") {
            is_kept = icon.split(':').next().is_some_and(&is_wanted);
        } else if line.starts_with("  ///") {
            is_kept = false;
        } else if !line.starts_with(' ') {
            is_kept = true;
        }
        let end = start + line.len();
        if is_kept {
            // The end of the line before ends the comment.
            let kept = start.saturating_sub(1)..end;
            less[kept.clone()].copy_from_slice(&text.as_bytes()[kept]);
        }
        start = end;
    }
    String::from_utf8(less).expect("whole lines")
}

impl<'a> Checker<'a> {
    /// The syntax tree of a file, where icons can be missing.
    pub fn parsed(&self, file: FileId) -> &'a Parsed {
        let mut icons = self.used.icons.iter();
        let found = icons.find(|(of, _)| *of == file);
        found.map_or_else(|| &**self.project.parsed(file), |(_, parsed)| parsed)
    }

    /// Whether icons can be missing in this one.
    pub fn is_part(&self, file: FileId) -> bool {
        self.used.icons.iter().any(|(of, _)| *of == file)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mosaic_ir::mono::{MonoOptions, mono_with};
    use mosaic_ir::print;
    use mosaic_syntax::ast::{ItemKind, TypeMember};

    use super::*;
    use crate::used::check_with;
    use crate::{Checked, check, diagnose, load};

    /// The icons of a file, each with its name and all that is written about it, except for the words that describe it.
    fn icons(parsed: &Parsed) -> Vec<(String, String)> {
        assert!(parsed.is_ok(), "{:?}", parsed.diagnostics);
        let sets = parsed.module.items.iter().map(|item| match &item.kind {
            ItemKind::Extend(set) => &set.members,
            other => panic!("not a set of icons: {other:?}"),
        });
        let icons = sets.flatten().map(|member| match member {
            TypeMember::Const { decl, .. } => (decl.name.name.to_string(), format!("{decl:?}")),
            other => panic!("not an icon: {other:?}"),
        });
        icons.collect()
    }

    #[test]
    fn what_is_left_stands_where_it_stood() {
        let project = Project::new();
        let mut files = project.files();
        let file = files.find(|file| project.has_icons(*file)).unwrap();
        let text = &project.sources.file(file).text;
        let all = icons(project.parsed(file));
        assert!(all.len() > 2000, "only {} icons", all.len());
        for part in [1, 2, 3, 500, 5000] {
            for first in 0..part.min(3) {
                let wanted: Vec<_> = all.iter().skip(first).step_by(part).cloned().collect();
                let names: Set<&str> = wanted.iter().map(|(name, _)| name.as_str()).collect();
                let less = with_only(text, |name| names.contains(name));
                assert_eq!(less.len(), text.len());
                assert_eq!(icons(&mosaic_syntax::parse(file, &less)), wanted);
            }
        }
        let none = with_only(text, |_| false);
        assert_eq!(icons(&mosaic_syntax::parse(file, &none)), []);
    }

    /// What a check says, and the code of the program and of all that it uses.
    fn all_of(project: &Project, checked: Checked) -> String {
        let said = format!("{:#?}", checked.diagnostics);
        let comps = checked.program.comps.iter();
        let own = comps.filter(|comp| !project.is_std(comp.span.file) && comp.generics.is_empty());
        let options = MonoOptions {
            roots: own.map(|comp| comp.path).collect(),
            exported: false,
            ..MonoOptions::default()
        };
        match mono_with(checked.program, &options) {
            Ok(program) => said + &print::program(&program),
            Err(wrong) => format!("{said}{wrong:?}"),
        }
    }

    /// The examples use no icon that is left out, and become the same.
    #[test]
    fn programs_stay_the_same() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        let mut projects = vec![("the library", Project::new())];
        for name in [
            "counter.mos",
            "invite_row.mos",
            "files.mos",
            "mail",
            "apps/board",
        ] {
            projects.push((name, load(folder.join(name)).project));
        }
        for (name, project) in projects {
            let less = check_with(&project, &[], None, &used_icons(&project));
            let less = all_of(&project, less.expect("nothing is missing"));
            let all = check_with(&project, &[], None, &[]).unwrap();
            // Without `assert_eq`, which would show both.
            assert!(less == all_of(&project, all), "{name}");
        }
    }

    #[test]
    fn a_wrong_name_gets_the_same_help() {
        for (icon, better) in [
            (".wify", "`.wifi`"),
            ("IconData.wify", "`wifi`"),
            (".bike", "`.person_cycling`"),
            (".picture", "`.image_down`"),
            (".personCycling", "`.person_cycling`"),
            ("\"person-cycling\"", "`.person_cycling`"),
            ("\"Person Cyclin\"", "`.person_cycling`"),
            (".zebra", "`mosaic icons zebra`"),
        ] {
            let mut code = format!("component Page {{ Icon({icon}, label: \"It\") }}\n");
            if icon.starts_with("IconData") {
                code.insert_str(0, "import std.style.{IconData}\n\n");
            }
            let project = Project::single("page.mos", code);
            let less = diagnose(&project).diagnostics;
            assert_eq!(less, check(&project).diagnostics);
            let said = format!("{less:?}");
            assert!(said.contains(better), "{icon}: {said}");
        }
    }

    #[test]
    fn a_program_with_the_list_has_all() {
        let code = "import std.icons.{icons}\n\ncomponent Page { Text(\"${icons.count}\") }\n";
        let project = Project::single("page.mos", code);
        assert!(used_icons(&project).is_empty());
        assert_eq!(diagnose(&project).diagnostics, []);
    }

    #[test]
    fn every_program_has_its_own() {
        let code = |icon| format!("component Page {{ Icon(.{icon}, label: \"It\") }}\n");
        let names = |project: &Project| -> Vec<String> {
            let [(_, parsed)] = &used_icons(project)[..] else {
                panic!("there is one file with icons");
            };
            let icons = icons(parsed).into_iter().map(|(name, _)| name);
            icons.filter(|name| name.starts_with("person_")).collect()
        };
        let mut one = Project::single("page.mos", code("person_cycling"));
        let two = Project::single("page.mos", code("person_running"));
        assert_eq!(names(&one), ["person_cycling"]);
        assert_eq!(names(&two), ["person_running"]);
        let page = one.find("page.mos").unwrap();
        for icon in ["person_running", "person_cycling"] {
            one.set_file(page, code(icon));
            assert_eq!(names(&one), [icon]);
            assert_eq!(diagnose(&one).diagnostics, []);
        }
        one.remove_file(page);
        assert_eq!(names(&one), [] as [&str; 0]);
    }
}
