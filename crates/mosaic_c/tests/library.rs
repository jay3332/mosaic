//! `mosaic build --lib`: a library of `library/music.mos`, which the C program `library/use.c` uses, linked into it and loaded by it.
//!
//! What this is linked with is built from the source, which takes some minutes the first time. `MOSAIC_EMBED_LIBRARY` names a finished one, with the
//! features `embed,bundled-fonts,shaping,images`.

use std::path::{Path, PathBuf};
use std::process::Command;

use mosaic_c::driver::Links;
use mosaic_c::whole::{self, Error, Front, Library, Whole};
use mosaic_c::{Exports, Linked, Options, Target};
use mosaic_check::{Checked, Project, check, exports};
use mosaic_ir::Optimize;

const MUSIC: &str = include_str!("library/music.mos");
const LOG: &str = include_str!("library/music.txt");

fn checked(name: &str, text: &str) -> (Project, Checked, Exports) {
    let project = Project::single(&format!("{name}.mos"), text);
    let checked = check(&project);
    let all: Vec<_> = checked.diagnostics.iter().map(|d| &d.message).collect();
    assert!(checked.is_ok(), "{all:?}");
    let found = exports(&project, &checked);
    let exports = Exports {
        name: name.to_owned(),
        comps: found.components,
        funcs: found.functions,
        has_windows: false,
    };
    (project, checked, exports)
}

fn run(command: &mut Command) -> String {
    let done = command
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    let (out, err) = (text(&done.stdout), text(&done.stderr));
    assert!(
        done.status.success(),
        "{command:?}: {}\n{out}\n{err}",
        done.status
    );
    out
}

fn build(linked: Linked, sanitize: bool) -> PathBuf {
    let (project, checked, exports) = checked("music", MUSIC);
    let options = Options {
        sanitize,
        check_core: sanitize,
        library: Some(linked),
        ..Options::release(Target::host(), Optimize::Balanced)
    };
    let folder =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("library_{linked:?}_{sanitize}"));
    let file = folder.join(match linked {
        Linked::Static => "libmusic.a",
        Linked::Shared => "libmusic.so",
    });
    let given = std::env::var_os("MOSAIC_EMBED_LIBRARY").map(PathBuf::from);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let whole = Whole {
        options: &options,
        component: None,
        fronts: &[Front::Hidden],
        library: given
            .as_deref()
            .map_or(Library::Source(&root), Library::File),
        extra: &[],
        link: &[],
        links: &Links::default(),
        cache: &Path::new(env!("CARGO_TARGET_TMPDIR")).join("library_cache"),
        program: &file,
    };
    whole::build_library(checked.program, project.sources(), &whole, &exports)
        .expect("it is built");
    file
}

/// Builds the program in C and compares what it says.
fn use_it(linked: Linked, sanitize: bool) {
    let library = build(linked, sanitize);
    let folder = library.parent().unwrap();
    let program = folder.join("use");
    let mut command = Command::new("clang");
    command
        .args(["-std=c11", "-g", "-Wall", "-Wextra", "-Werror", "-I"])
        .arg(folder);
    if sanitize {
        command.args(["-fsanitize=address,undefined", "-fno-sanitize-recover=all"]);
    }
    command.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/library/use.c"));
    run(command
        .arg(&library)
        .args(["-lm", "-lpthread", "-ldl", "-o"])
        .arg(&program));
    let said = run(Command::new(&program).env("LD_LIBRARY_PATH", folder));
    assert_eq!(said, LOG, "{linked:?}");
}

#[test]
#[ignore = "builds the library with the windows, which takes minutes"]
fn a_program_in_c() {
    use_it(Linked::Shared, false);
    use_it(Linked::Static, true);
}

#[test]
#[ignore = "builds the library with the windows, which takes minutes"]
fn only_the_header_is_seen() {
    let library = build(Linked::Shared, false);
    let header = std::fs::read_to_string(library.with_file_name("music.h")).unwrap();
    let names = run(Command::new("nm")
        .args(["-D", "--defined-only"])
        .arg(&library));
    let names: Vec<&str> = names
        .lines()
        .filter_map(|line| line.rsplit(' ').next())
        .collect();
    assert!(names.contains(&"track_row_set_is_new") && names.contains(&"mosaic_pixels"));
    for name in names {
        assert!(
            header.contains(&format!("{name}(")),
            "{name} isn't in the header"
        );
    }
    // A program in C++ can use it too.
    let program = "#include \"music.h\"\nint main() { return music_half(4) - 2; }\n";
    let source = library.with_file_name("use.cpp");
    std::fs::write(&source, program).unwrap();
    let to = library.with_file_name("use_cpp");
    run(Command::new("clang++")
        .args(["-Wall", "-Wextra", "-Werror"])
        .args([&source, &library])
        .arg("-o")
        .arg(&to));
    run(Command::new(&to).env("LD_LIBRARY_PATH", library.parent().unwrap()));
}

/// What the build of a library with this text says.
fn wrong(text: &str) -> String {
    let (project, checked, exports) = checked("music", text);
    let options = Options {
        library: Some(Linked::Shared),
        ..Options::release(Target::host(), Optimize::Balanced)
    };
    match whole::translate_library(checked.program, project.sources(), &options, &exports) {
        Err(Error::Program(diagnostic)) => format!("{}: {}", diagnostic.code, diagnostic.message),
        other => panic!("{other:?}"),
    }
}

#[test]
fn what_c_has_nothing_like() {
    assert_eq!(
        wrong(
            "export component Names {\n  property names: Map<string, int>\n  Text(\"${names.count}\")\n}\n"
        ),
        "export.type: the property `names` of `Names` has the type `Map<string, int>`, which C has nothing like"
    );
    assert_eq!(
        wrong(
            "export component Card {\n  property header: View\n  property children: View\n  Column {\n    header\n    children\n  }\n}\n"
        ),
        "export.type: the property `header` of `Card` has the type `View`, which C has nothing like"
    );
    assert_eq!(
        wrong(
            "export component UrlField { Text(\"a\") }\nexport component URLField { Text(\"b\") }\n"
        ),
        "export.name: two exports of the library are called `url_field_new` in C"
    );
}

/// Properties with defaults, with one that depends on another; a view property is left out.
#[test]
fn the_header_of_a_small_library() {
    let text = "export struct Point { x: float, y: float }\nexport enum Size { case small, case very_large }\nexport func turned(p: Point) -> Point = Point(x: -p.y, y: p.x)\nexport func all() -> List<int> = [1]\n\
        export component Card {\n  property title: string\n  property class: string? = title\n  property size: Size = .small\n  property tags: List<string> = []\n  property width: float? = none\n  property children: View\n  event close(at: Point)\n\
        Column(on click => close(Point(x: 1, y: 2))) { \n    Text(class ?? \"\")\n    if size == .small || width != none { Text(\"${tags.count}\") }\n    children\n  }\n}\n";
    let (project, checked, exports) = checked("small", text);
    let options = Options {
        library: Some(Linked::Shared),
        ..Options::release(Target::host(), Optimize::Balanced)
    };
    let output =
        whole::translate_library(checked.program, project.sources(), &options, &exports).unwrap();
    let header = output.header.unwrap().text;
    let own = &header[header.find("#ifndef SMALL_H").unwrap()..];
    assert_eq!(
        own,
        "#ifndef SMALL_H
#define SMALL_H

#include <stddef.h>

#ifdef __cplusplus
extern \"C\" {
#endif

typedef enum small_size {
  SMALL_SIZE_SMALL,
  SMALL_SIZE_VERY_LARGE,
} small_size;

typedef struct small_point {
  double x;
  double y;
} small_point;

// `Card`, which is there as soon as it has `title`
typedef struct card card;
card *card_new(void);
void card_free(card *view); // null does nothing
mosaic_view *card_view(card *view);
// False when the value can't be one of the property, which keeps the one it has.
// An optional number, enum or struct is a pointer to it, or null for none.
bool card_set_title(card *view, const char *title);
bool card_set_class(card *view, const char *class_);
bool card_set_size(card *view, small_size size);
bool card_set_tags(card *view, const char *const *tags, size_t tags_count);
bool card_set_width(card *view, const double *width);
// `call` gets `context`, and null hears nothing.
void card_on_close(card *view, void (*call)(void *context, small_point at), void *context);

// Texts in a result stay until one of these functions is called again.
small_point small_turned(small_point p);

// `all` takes or gives something that C has nothing like.

#ifdef __cplusplus
}
#endif
#endif
"
    );
    assert!(!header.contains("mosaic_run"), "it has no windows");
}
