//! Prints the tree and diagnostics of files: `cargo run -p mosaic_syntax --example parse -- [--quiet] file.mos …`.

use mosaic_base::FileId;
use mosaic_syntax::tree::Tree;

fn main() {
    let mut quiet = false;
    for path in std::env::args().skip(1) {
        if path == "--quiet" {
            quiet = true;
            continue;
        }
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("{path}: {error}");
                continue;
            }
        };
        let parsed = mosaic_syntax::parse(FileId(0), &text);
        if !quiet {
            println!("{}", Tree::from(&parsed.module));
        }
        for d in &parsed.diagnostics {
            let before = &text[..d.span.start as usize];
            let line = before.matches('\n').count() + 1;
            let column = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
            println!(
                "{path}:{line}:{column}: {:?} {}: {}",
                d.severity, d.code, d.message
            );
            for fix in &d.fixes {
                println!("    fix ({:?}): {}", fix.status, fix.title);
            }
        }
    }
}
