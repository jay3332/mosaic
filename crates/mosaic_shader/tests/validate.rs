//! Has other programs read the translations, on every computer: `naga` for WGSL and GLSL.

mod common;

use mosaic_shader::{Kernel, Language, translate};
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
        let given = "fn mo_zero() -> u32 { return 0u; }\nfn mo_keep() {}\n";
        let text = module.text.clone() + given + "@compute @workgroup_size(1) fn main() {}\n";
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
        // The second one is for some versions of Mesa.
        for first in ["", "#define mo_more 1\n"] {
            let text = format!(
                "#version 450 core\n{first}{}void main() {{}}\n",
                module.text
            );
            let options = naga::front::glsl::Options::from(naga::ShaderStage::Fragment);
            let parsed = naga::front::glsl::Frontend::default()
                .parse(&options, &text)
                .unwrap_or_else(|error| panic!("{}: {}", case.name, error.emit_to_string(&text)));
            validate(&parsed, &text, &case.name);
        }
    }
}

/// Every function as a kernel, with a value of each parameter for every item, and with one for all. The GLSL of kernels has uniforms of its
/// own and `atomicMin`, which `naga` doesn't know: the tests of `mosaic_compute` give it to drivers and browsers.
#[test]
fn kernels_are_valid() {
    let (program, cases) = common::cases();
    let mut exact = 0;
    for case in &cases {
        let decl = &program.funcs[case.func];
        for all in [true, false] {
            let mut each = vec![all; decl.params as usize];
            if let Some(first) = each.first_mut() {
                *first = true;
            }
            let kernel = match Kernel::new(&program, case.func, &each) {
                Ok(kernel) => kernel,
                // There are many of these, on purpose.
                Err(problems) if common::size_of_arguments(case) > 6 => {
                    assert!(problems[0].code == "gpu.unsupported");
                    continue;
                }
                Err(problems) => panic!("{}: {problems:#?}", case.name),
            };
            exact += usize::from(kernel.exact);
            let parsed = naga::front::wgsl::parse_str(&kernel.wgsl)
                .unwrap_or_else(|e| panic!("{}: {}", case.name, e.emit_to_string(&kernel.wgsl)));
            validate(&parsed, &kernel.wgsl, &case.name);
        }
    }
    assert!(exact > 60, "{exact}");
}

/// Lists that every item can read anywhere.
#[test]
fn kernels_with_whole_lists_are_valid() {
    let program = common::compile(include_str!("whole.mos"));
    for (name, each) in [
        ("blurred", &[true, false][..]),
        ("strict", &[true, false]),
        ("chosen", &[false, true, false, false]),
        ("nearest", &[true, false]),
    ] {
        let kernel = Kernel::new(&program, common::find(&program, name), each)
            .unwrap_or_else(|problems| panic!("{name}: {problems:#?}"));
        let parsed = naga::front::wgsl::parse_str(&kernel.wgsl)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&kernel.wgsl)));
        validate(&parsed, &kernel.wgsl, name);
        assert_eq!(kernel.pixels, "", "{name}");
        // With other words for what `naga` doesn't know.
        let (before, after) = kernel
            .compute
            .split_once("uniform uvec4 mo_c[")
            .expect("numbers");
        let (count, after) = after.split_once("];").expect("a count");
        let after = after.replace(
            "atomicMin(mo_least, mo_i)",
            "mo_least = min(mo_least, mo_i)",
        );
        let text = format!(
            "#version 450 core\n{before}layout(std140, binding = 9) uniform Numbers {{ uvec4 mo_c[{count}]; }};{after}"
        );
        let text = text.replace("writeonly ", "");
        let options = naga::front::glsl::Options::from(naga::ShaderStage::Compute);
        let parsed = naga::front::glsl::Frontend::default()
            .parse(&options, &text)
            .unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&text)));
        validate(&parsed, &text, name);
        assert_eq!(kernel.params[0].each, each[0]);
    }
}
