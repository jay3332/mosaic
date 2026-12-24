//! Formats files: `cargo run -p mosaic_syntax --example format -- [--write | --check] file.mos …`.
//!
//! Without an option the result goes to the output. `--check` only names the files that would change.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut mode = String::new();
    let mut failed = false;
    for path in std::env::args().skip(1) {
        if path.starts_with("--") {
            mode = path;
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("{path}: {error}");
                failed = true;
                continue;
            }
        };
        let formatted = match mosaic_syntax::format(&text) {
            Ok(formatted) => formatted,
            Err(diagnostics) => {
                for d in diagnostics {
                    let line = text[..d.span.start as usize].matches('\n').count() + 1;
                    eprintln!("{path}:{line}: {}: {}", d.code, d.message);
                }
                failed = true;
                continue;
            }
        };
        match mode.as_str() {
            "--write" if formatted != text => {
                if let Err(error) = std::fs::write(&path, formatted) {
                    eprintln!("{path}: {error}");
                    failed = true;
                }
            }
            "--check" if formatted != text => {
                println!("{path}");
                failed = true;
            }
            "--write" | "--check" => {}
            _ => print!("{formatted}"),
        }
    }
    ExitCode::from(u8::from(failed))
}
