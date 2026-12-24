//! What can't be on a graphics card, and texts of shaders.

mod common;

#[test]
fn all_cases_can_be_translated() {
    let (program, cases) = common::cases();
    let funcs: Vec<_> = cases.iter().map(|case| case.func).collect();
    for language in mosaic_shader::Language::ALL {
        let module =
            mosaic_shader::translate(&program, &funcs, language).expect("every one could be");
        if let Ok(to) = std::env::var("MOSAIC_WRITE") {
            std::fs::write(format!("{to}/all.{}", language.name()), &module.text).unwrap();
        }
    }
}
