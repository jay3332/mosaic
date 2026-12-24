//! Has other programs read the translations, on every computer: `naga` for WGSL and GLSL.

mod common;

use mosaic_shader::{Language, translate};
use naga::valid::{Capabilities, ValidationFlags, Validator};

fn validate(module: &naga::Module, text: &str, name: &str) {
    let result = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(module);
    if let Err(error) = result {
        panic!("{name}: {}", error.emit_to_string(text));
    }
}

#[test]
fn wgsl_is_valid() {
    let (program, cases) = common::cases();
    for case in &cases {
        let module = translate(&program, &[case.func], Language::Wgsl).expect("it could be");
        let text = module.text.clone() + "@compute @workgroup_size(1) fn main() {}\n";
        let parsed = naga::front::wgsl::parse_str(&text)
            .unwrap_or_else(|error| panic!("{}: {}", case.name, error.emit_to_string(&text)));
        validate(&parsed, &text, &case.name);
    }
}

/// `naga` has no older version than this one, so words that only GLSL 3 doesn't have aren't found here. `browser.rs` and `opengl.rs` do that.
#[test]
fn glsl_is_valid() {
    let (program, cases) = common::cases();
    for case in &cases {
        let module = translate(&program, &[case.func], Language::Glsl).expect("it could be");
        let text = format!("#version 450 core\n{}void main() {{}}\n", module.text);
        let options = naga::front::glsl::Options::from(naga::ShaderStage::Fragment);
        let parsed = naga::front::glsl::Frontend::default()
            .parse(&options, &text)
            .unwrap_or_else(|error| panic!("{}: {}", case.name, error.emit_to_string(&text)));
        validate(&parsed, &text, &case.name);
    }
}
