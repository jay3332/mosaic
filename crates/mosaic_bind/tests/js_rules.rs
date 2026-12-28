//! Small declarations and what becomes of them: `tests/js/rules.txt`. `UPDATE=1` writes what stands behind each `=>`.

mod common;

use std::path::Path;

use common::{golden, path, sound};
use mosaic_bind::{JsOptions, bind_js};

#[test]
fn rules() {
    let text = std::fs::read_to_string(path("js/rules.txt")).unwrap();
    let project = Path::new(env!("CARGO_TARGET_TMPDIR")).join("bind-rules");
    let folder = project.join("node_modules/x");
    std::fs::create_dir_all(&folder).unwrap();
    let about = r#"{"version": "1.0.0", "types": "index.d.ts"}"#;
    std::fs::write(folder.join("package.json"), about).unwrap();
    let options = JsOptions {
        project,
        ..JsOptions::default()
    };
    let mut out = String::new();
    for case in format!("\n{text}").split("\n# ").skip(1) {
        let (title, rest) = case.split_once('\n').unwrap();
        let declarations = rest.split("\n=>\n").next().unwrap().trim();
        std::fs::write(folder.join("index.d.ts"), declarations).unwrap();
        let bound = bind_js("x", &options).unwrap_or_else(|problem| panic!("{title}: {problem}"));
        sound(&bound);
        // Only what is inside of the block, and what is left out.
        let (_, block) = bound.text.split_once("version \"1\" {").unwrap();
        let written: String = block
            .lines()
            .filter(|line| !matches!(line.trim(), "" | "}" | "// Left out:"))
            .map(|line| format!("{}\n", line.trim_end()))
            .collect();
        out += &format!("# {title}\n{declarations}\n=>\n{written}\n");
    }
    out.pop();
    golden("js/rules.txt", &out);
}
