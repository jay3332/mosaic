//! Writes the declarations of a library, as `mosaic bind` does, but without the rest of Mosaic:
//!
//! ```sh
//! cargo run -p mosaic_bind --example bind -- zlib.h --link z --only 'crc32,gz*'
//! cargo run -p mosaic_bind --example bind -- marked --project some/folder -o src/marked.mos
//! ```
//!
//! The declarations go to standard output or to `-o`, and what somebody has to look at to standard error.

use std::process::ExitCode;

use mosaic_bind::{Args, Bound, Problem};

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.is_empty() || words.iter().any(|word| word == "--help") {
        println!("{}", Args::HELP);
        return ExitCode::SUCCESS;
    }
    match run(words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("error: {problem}");
            ExitCode::FAILURE
        }
    }
}

fn run(words: Vec<String>) -> Result<(), Problem> {
    let args = Args::read(words)?;
    let bound = args.bind()?;
    let name = match &args.output {
        Some(path) => {
            let shown = path.display();
            std::fs::write(path, &bound.text)
                .map_err(|error| Problem::new(format!("`{shown}` can't be written: {error}")))?;
            shown.to_string()
        }
        None => {
            print!("{}", bound.text);
            format!("{}.mos", bound.module)
        }
    };
    show(&bound, &name);
    Ok(())
}

/// Says what somebody has to know and to look at.
fn show(bound: &Bound, name: &str) {
    const MOST: usize = 10;
    for warning in &bound.warnings {
        eprintln!("warning: {warning}");
    }
    let checks = bound.checks();
    let declared = bound.library.items().count() + bound.library.enums.len();
    let left_out = bound.library.left_out.len();
    eprintln!(
        "{declared} declarations, {left_out} left out, {} to check",
        checks.len()
    );
    for check in checks.iter().take(MOST) {
        let what = check
            .name
            .map_or(String::new(), |name| format!("`{name}`: "));
        eprintln!("  {name}:{} {what}{}", check.line, check.doubt.question);
    }
    if checks.len() > MOST {
        eprintln!("  and {} more: search for `// Check:`", checks.len() - MOST);
    }
}
