//! Makes the values of the standard theme for programs that are shown. The checker doesn't compile themes yet. When it does, this file
//! goes away.

#[cfg(feature = "show")]
#[path = "../mosaic_interp/tests/components/theme.rs"]
mod theme;

#[cfg(not(feature = "show"))]
fn main() {
    println!("cargo::rerun-if-changed=build.rs");
}

#[cfg(feature = "show")]
fn main() {
    use mosaic_interp::platform::Memory;
    use mosaic_interp::tools::{Session, Setup};

    for path in [
        "build.rs",
        "../../std",
        "../mosaic_interp/tests/components/theme.rs",
    ] {
        println!("cargo::rerun-if-changed={path}");
    }
    let out = std::env::var("OUT_DIR").expect("cargo sets it");
    let program = "component Empty {\n  Text(\"\")\n}\n";
    let program = compile(&mosaic_check::Project::single("main.mos", program));
    for (name, dark) in [("light", false), ("dark", true)] {
        let tokens = theme::tokens(&program, dark);
        // A recording in which nothing happens has a form for them already.
        let platform = Box::new(Memory::default());
        let session = Session::record(
            program.clone(),
            platform,
            Setup::default(),
            Default::default(),
        );
        let mut recording = session
            .expect("nothing can be wrong")
            .recording()
            .expect("it is recorded");
        recording.setup.tokens = tokens;
        std::fs::write(format!("{out}/{name}.json"), recording.to_text())
            .expect("the folder is there");
    }
}

#[cfg(feature = "show")]
fn compile(project: &mosaic_check::Project) -> std::rc::Rc<mosaic_ir::Program> {
    use mosaic_ir::mono::{MonoOptions, mono_with};

    let all = MonoOptions {
        keep_all: true,
        ..MonoOptions::default()
    };
    let program = mono_with(mosaic_check::check(project).program, &all);
    std::rc::Rc::new(program.expect("the library has no mistakes"))
}
