//! Says how large the stack of the WebAssembly module is.

/// The checker follows a program as deep as the parser lets it nest, which takes up to 1 MB. Next to it there is the stack of
/// the browser, which nobody can set: `playground/test/deep.mjs` has the programs that try both.
const STACK: u32 = 4 << 20;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_FAMILY").is_ok_and(|family| family == "wasm") {
        println!("cargo::rustc-link-arg-cdylib=-zstack-size={STACK}");
    }
}
