mod common;
#[test]
fn file() {
    let source = std::fs::read_to_string(std::env::var("SOURCE").unwrap()).unwrap();
    let program = common::lower(&source);
    if std::env::var("SHOW").is_ok() { println!("{}", mosaic_ir::print::program(&program)); }
    println!("{:#?}", common::run(&program));
}
