//! One large function takes no more memory than a program of its size should. Only on Linux, where a shell can limit it.

use std::env::current_exe;
use std::process::Command;

use crate::small::same;

/// A function with this many statements, which change a text and a list.
pub fn source(statements: usize) -> String {
    let body: String = (0..statements)
        .map(|i| match i % 4 {
            0 => format!("  if text.count > {} {{ text = \"\" }}\n", i % 50),
            1 => format!("  text += all[{i} % all.count]\n"),
            2 => format!("  if all.count > 8 {{ all = [text, \"${{text}}{i}\"] }}\n"),
            _ => "  all.push(text)\n".to_owned(),
        })
        .collect();
    format!(
        "func large(first: string) -> List<string> {{\n  var text = first\n  var all = [first]\n{body}  return all\n}}\n"
    )
}

#[test]
fn large_functions_need_little_memory() {
    let this = current_exe().expect("a running test has a file");
    // Most of this is the stacks of threads, which stay empty.
    let run = "ulimit -v 2600000 && exec \"$0\" --exact --ignored large::one_large_function";
    let output = Command::new("sh").arg("-c").arg(run).arg(this).output();
    let output = output.expect("a shell");
    assert!(output.status.success(), "{output:?}");
}

#[test]
#[ignore = "the test above runs it with a limit"]
fn one_large_function() {
    same(&format!(
        "{}func start() -> List<string> = large(\"a\")",
        source(4_000)
    ));
}
