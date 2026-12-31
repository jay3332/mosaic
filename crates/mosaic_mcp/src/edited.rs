//! `mosaic check --edited`: what programs for agents run after each change of a file.
//!
//! They call it a hook. Each of them writes what has happened to standard input as JSON, and reads there what the agent should learn about
//! it, but each has other names for everything. So the paths are looked for wherever they can be, and the answer has the form of whoever
//! asks. Without a problem there is no answer, because an agent pays for every word.

use std::path::{Path, PathBuf};

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_tools::{Answer, Failure, Style, View, Workspace};

use crate::problems;

/// How many problems an agent gets after one change. It has the rest with `mosaic check`.
const LIMIT: usize = 10;
/// How many packages are checked after one change.
const PACKAGES: usize = 4;
/// How deeply a string with JSON can lie in another one.
const DEPTH: usize = 2;

/// What is in the names of tools that change files. Some programs run this after every tool.
const CHANGES: [&str; 8] = [
    "edit", "write", "create", "patch", "replace", "insert", "modify", "update",
];

/// The lines of a patch that name a file which is there afterwards.
const PATCHED: [&str; 3] = ["*** Update File: ", "*** Add File: ", "*** Move to: "];

/// Checks what an event is about, and gives what to write to standard output. Relative paths begin in `folder`, unless the event has
/// another one.
pub fn edited(event: &str, folder: &Path) -> Result<String, Failure> {
    let event = Json::parse(event.trim()).map_err(|_| {
        // Not the number for a wrong use, which is 2: in some programs that stops the agent.
        Failure::tool("standard input isn't an event in JSON").hint(
            "Programs for agents run `mosaic check --edited` by themselves. For a person there is `mosaic check`.",
        )
    })?;
    let tool = ["tool_name", "toolName", "tool_profile.name"]
        .iter()
        .find_map(|name| event.at(name)?.as_str())
        .map(str::to_lowercase);
    if tool.is_some_and(|tool| !CHANGES.iter().any(|word| tool.contains(word))) {
        return Ok(String::new());
    }
    let folder = ["cwd", "workspace_roots.0"]
        .iter()
        .find_map(|name| event.at(name)?.as_str())
        .map_or_else(|| folder.to_owned(), |named| folder.join(named));
    let mut files = Vec::new();
    collect(&event, 0, &mut files);
    let mut files: Vec<PathBuf> = files.iter().map(|file| folder.join(file)).collect();
    files.retain(|file| file.is_file());
    files.dedup();
    let said = check(&files);
    if said.is_empty() {
        return Ok(String::new());
    }
    Ok(answer(
        &event,
        &format!("`mosaic check` after this change:\n{said}"),
    ))
}

/// Finds everything that can be the path of a file of Mosaic.
fn collect(value: &Json, depth: usize, files: &mut Vec<String>) {
    match value {
        Json::Str(text) => {
            let mut add = |path: &str| {
                if is_ours(path) && !files.iter().any(|known| known == path) {
                    files.push(path.to_owned());
                }
            };
            if text.contains('\n') {
                let lines = text.lines();
                let named = lines.flat_map(|line| PATCHED.iter().map(|how| line.strip_prefix(how)));
                named.flatten().for_each(|path| add(path.trim()));
            } else {
                add(text);
            }
            // Some pack the arguments of a tool into a string.
            if depth < DEPTH
                && text.trim_start().starts_with('{')
                && let Ok(inner) = Json::parse(text)
            {
                collect(&inner, depth + 1, files);
            }
        }
        Json::Arr(items) => items.iter().for_each(|item| collect(item, depth, files)),
        Json::Obj(fields) => fields
            .iter()
            .for_each(|(_, field)| collect(field, depth, files)),
        _ => {}
    }
}

fn is_ours(path: &str) -> bool {
    let path = Path::new(path);
    path.extension().is_some_and(|end| end == "mos")
        || path.file_name().is_some_and(|name| name == "mosaic.toml")
}

/// The errors of the packages of some files, and all problems of the files themselves.
fn check(files: &[PathBuf]) -> String {
    let mut said: Vec<String> = Vec::new();
    let mut open: Vec<Workspace> = Vec::new();
    for file in files {
        if open.iter().any(|known| known.file_at(file).is_some()) || open.len() == PACKAGES {
            continue;
        }
        match Workspace::open(file) {
            Ok(workspace) => {
                let view = View {
                    limit: usize::MAX,
                    first: workspace.file_at(file),
                };
                let mut report = workspace.report(view);
                let edited: Vec<_> = files.iter().filter_map(|f| workspace.file_at(f)).collect();
                // What was wrong elsewhere before isn't said after each change.
                report
                    .problems
                    .retain(|problem| problem.is_error() || edited.contains(&problem.span.file));
                if !report.problems.is_empty() {
                    let shown = report.problems.len().min(LIMIT);
                    report.omitted = report.errors + report.warnings - shown;
                    report.problems.truncate(LIMIT);
                    said.push(problems::text(&report));
                }
                open.push(workspace);
            }
            Err(failure) => said.push(failure.text(Style::default())),
        }
    }
    said.join("\n")
}

/// The answer in the form of the program that asks.
fn answer(event: &Json, text: &str) -> String {
    let name = event.get("hook_event_name").and_then(Json::as_str);
    let answer = match name {
        Some(name @ ("PostToolUse" | "AfterTool")) => obj! {
            "hookSpecificOutput" => obj! { "hookEventName" => name, "additionalContext" => text }
        },
        _ if event.get("toolName").is_some() => obj! { "additionalContext" => text },
        Some(_) => obj! { "additional_context" => text },
        None if event.get("tool_profile").is_some() => obj! { "additional_context" => text },
        None => return format!("{text}\n"),
    };
    format!("{answer}\n")
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::*;

    const WRONG: &str = "component A {\n  Text(1 + \"a\" * 2)\n}\n";
    const RIGHT: &str = "export component B {\n  Text(\"b\")\n}\n";

    /// A package with a wrong and a right file, there as long as this value.
    struct Package(PathBuf);

    impl Package {
        fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("mosaic edited {} {name}", process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("src")).unwrap();
            fs::write(
                folder.join("mosaic.toml"),
                "name = \"small\"\nversion = \"0.1.0\"\n",
            )
            .unwrap();
            fs::write(folder.join("src/wrong.mos"), WRONG).unwrap();
            fs::write(folder.join("src/right.mos"), RIGHT).unwrap();
            Self(folder)
        }

        /// What is answered to an event, in which `HERE` is the folder.
        fn told(&self, event: &str) -> String {
            let here = self.0.display().to_string().replace('\\', "\\\\");
            edited(&event.replace("HERE", &here), Path::new("/")).unwrap()
        }
    }

    impl Drop for Package {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn everybody_gets_an_answer_in_their_form() {
        let package = Package::new("forms");
        let has = |event: &str, path: &str| {
            let told = package.told(event);
            let json = Json::parse(told.trim()).unwrap_or_else(|_| panic!("{told}"));
            let text = json.at(path).and_then(Json::as_str).unwrap_or_default();
            assert!(text.contains("wrong.mos:2:"), "{event}\n{told}");
            json
        };
        let claude = r#"{"hook_event_name": "PostToolUse", "cwd": "HERE", "tool_name": "Edit", "tool_input": {"file_path": "HERE/src/wrong.mos", "old_string": "a", "new_string": "b"}}"#;
        let json = has(claude, "hookSpecificOutput.additionalContext");
        assert_eq!(
            json.at("hookSpecificOutput.hookEventName"),
            Some(&"PostToolUse".into())
        );
        let gemini = claude.replace("PostToolUse", "AfterTool");
        let json = has(&gemini, "hookSpecificOutput.additionalContext");
        assert_eq!(
            json.at("hookSpecificOutput.hookEventName"),
            Some(&"AfterTool".into())
        );
        let patch = r#"{"hook_event_name": "PostToolUse", "cwd": "HERE", "tool_name": "apply_patch", "tool_input": {"command": "*** Begin Patch\n*** Update File: src/wrong.mos\n@@\n-a\n+b\n*** End Patch"}}"#;
        has(patch, "hookSpecificOutput.additionalContext");
        let cursor = r#"{"hook_event_name": "postToolUse", "workspace_roots": ["HERE"], "tool_input": {"path": "src/wrong.mos"}}"#;
        has(cursor, "additional_context");
        let copilot =
            r#"{"cwd": "HERE", "toolName": "edit", "toolArgs": "{\"path\": \"src/wrong.mos\"}"}"#;
        has(copilot, "additionalContext");
        let standard = r#"{"tool_profile": {"name": "file.modify", "input": {"operations": [{"path": "HERE/src/wrong.mos"}]}}}"#;
        has(standard, "additional_context");
        let other = package.told(r#"{"file": "HERE/src/wrong.mos"}"#);
        assert!(other.starts_with("`mosaic check` after"), "{other}");
    }

    #[test]
    fn there_is_nothing_to_say_about_other_files() {
        let package = Package::new("others");
        for event in [
            "{}",
            r#"{"tool_input": {"file_path": "HERE/README.md"}}"#,
            r#"{"toolName": "view", "toolArgs": {"path": "HERE/src/wrong.mos"}}"#,
            r#"{"tool_input": {"file_path": "HERE/src/gone.mos"}}"#,
            r#"{"tool_input": {"content": "a text about\nsrc/wrong.mos"}}"#,
        ] {
            assert_eq!(package.told(event), "", "{event}");
        }
        assert!(edited("src/wrong.mos", Path::new("/")).is_err());
    }

    #[test]
    fn errors_count_wherever_they_are_and_warnings_where_somebody_works() {
        let package = Package::new("both");
        let right = r#"{"file": "HERE/src/right.mos"}"#;
        assert!(package.told(right).contains("wrong.mos:2:"));
        // The theme has a token for this distance.
        let warned = "import std.ui.{Base}\n\nexport component A {\n  Column(pad: 16px, gap: space.md) { \"a\" }\n}\n";
        fs::write(package.0.join("src/wrong.mos"), warned).unwrap();
        assert_eq!(package.told(right), "");
        let own = package.told(r#"{"file": "HERE/src/wrong.mos"}"#);
        assert!(own.contains("1 warning"), "{own}");
    }
}
