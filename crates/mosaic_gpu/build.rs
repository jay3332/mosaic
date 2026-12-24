//! Makes shaders shorter: programs contain them as text.

use std::path::Path;
use std::{env, fs};

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Without comments, and with spaces only between words, and between signs that would become another one.
fn shorter(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let line = line.split("//").next().unwrap_or_default().trim();
        if line.starts_with('#') {
            // For the preprocessor, which needs lines of their own.
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }
        for word in line.split_whitespace() {
            if let (Some(a), Some(b)) = (out.chars().next_back(), word.chars().next())
                && (is_word(a) && is_word(b) || a == b && "+-&|<>=".contains(a))
            {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

fn main() {
    println!("cargo::rerun-if-changed=src/shaders");
    let out = env::var("OUT_DIR").expect("set by cargo");
    for name in ["quad.vert", "quad.frag", "blur.vert", "blur.frag"] {
        let text = fs::read_to_string(Path::new("src/shaders").join(name)).expect("a shader");
        fs::write(Path::new(&out).join(name), shorter(&text))
            .expect("a file in the build directory");
    }
}
