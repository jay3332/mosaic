//! The driver: what it builds, keeps, and says.

use std::path::{Path, PathBuf};
use std::process::Command;

use mosaic_c::driver::{Build, Built, Error, Link, Links};
use mosaic_c::{File, Library, Options, Output, Target};
use mosaic_ir::Optimize;

/// A folder that is empty at first and gone at the end.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("driver_{name}_{}", std::process::id()));
        _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a folder");
        Self(path)
    }

    fn build(&self, options: &Options, files: &[File]) -> Result<Built, Error> {
        self.build_with(options, files, &Output::default(), &Links::NONE)
    }

    fn build_with(
        &self,
        options: &Options,
        files: &[File],
        output: &Output,
        links: &Links,
    ) -> Result<Built, Error> {
        let build = Build {
            options,
            output,
            extra: files,
            link: &[],
            links,
            cache: &self.0.join("cache"),
            program: &self.0.join("program"),
        };
        build.run()
    }

    fn says(&self) -> String {
        let done = Command::new(self.0.join("program"))
            .output()
            .expect("the program runs");
        String::from_utf8(done.stdout).expect("a text")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        _ = std::fs::remove_dir_all(&self.0);
    }
}

fn file(name: &str, text: impl Into<String>) -> File {
    File {
        name: name.into(),
        text: text.into(),
    }
}

/// There is no native library here, so this only links when the parts of the core that need it are left out.
fn program(header: &str, word: &str) -> Vec<File> {
    let library = "void mos_stopped(const char *c, const char *m, size_t n, const char *f, uint32_t l, uint32_t t) { (void)c, (void)m, (void)n, (void)f, (void)l, (void)t; }";
    let main = format!(
        "#include \"mosaic/program.h\"\n#include <stdio.h>\n#include {header:?}\n{library}\nint main(void) {{ mos_str s = MOS_FORMAT(MOS_I(NUMBER), MOS_C(' '));\n  printf(\"%.*s{word}\\n\", (int)s->bytes, s->text);\n  mos_str_drop(s);\n  return 0;\n}}\n"
    );
    vec![
        file("main.c", main),
        file(
            "other.c",
            "int other(void);\nint other(void) { return 1; }\n",
        ),
    ]
}

#[test]
fn only_what_changed_is_compiled_and_linked() {
    let folder = Folder::new("changed");
    let header = folder.0.join("number.h");
    std::fs::write(&header, "#define NUMBER 1\n").expect("written");
    let path = header.display().to_string();
    let options = Options::release(Target::host(), Optimize::Balanced);

    let first = folder
        .build(&options, &program(&path, "a"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((first.compiled, first.linked), (first.files, true));
    assert_eq!(folder.says(), "1 a\n");
    let again = folder.build(&options, &program(&path, "a")).unwrap();
    assert_eq!((again.compiled, again.linked), (0, false));
    let word = folder.build(&options, &program(&path, "b")).unwrap();
    assert_eq!((word.compiled, word.linked), (1, true));
    assert_eq!(folder.says(), "1 b\n");

    // A header that isn't a part of the program's text, with a time that is surely later.
    std::fs::write(&header, "#define NUMBER 2\n").expect("written");
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    std::fs::File::options()
        .append(true)
        .open(&header)
        .unwrap()
        .set_modified(later)
        .unwrap();
    let changed = folder.build(&options, &program(&path, "b")).unwrap();
    assert!(changed.compiled >= 1 && changed.linked, "{changed:?}");
    assert_eq!(folder.says(), "2 b\n");
}

/// Systems tidy up caches by the age of the files, and leave the folders.
#[test]
fn files_that_are_gone_from_the_cache_come_back() {
    fn remove_files(folder: &Path) {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            match entry.path().is_dir() {
                true => remove_files(&entry.path()),
                false => std::fs::remove_file(entry.path()).unwrap(),
            }
        }
    }
    let folder = Folder::new("tidied");
    let header = folder.0.join("number.h");
    std::fs::write(&header, "#define NUMBER 4\n").expect("written");
    let path = header.display().to_string();
    let options = Options::release(Target::host(), Optimize::Balanced);
    for word in ["a", "b"] {
        let built = folder.build(&options, &program(&path, word));
        let built = built.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(built.compiled, built.files);
        assert_eq!(folder.says(), format!("4 {word}\n"));
        remove_files(&folder.0.join("cache"));
    }
}

#[test]
fn several_can_build_the_same_at_once() {
    let folder = Folder::new("at_once");
    let header = folder.0.join("number.h");
    std::fs::write(&header, "#define NUMBER 3\n").expect("written");
    let (options, files) = (
        Options::release(Target::host(), Optimize::Size),
        program(&header.display().to_string(), "c"),
    );
    std::thread::scope(|scope| {
        for i in 0..4 {
            let (folder, options, files) = (&folder, &options, &files);
            scope.spawn(move || {
                let program = folder.0.join(format!("program{i}"));
                let build = Build {
                    options,
                    output: &Output::default(),
                    extra: files,
                    link: &[],
                    links: &Links::NONE,
                    cache: &folder.0.join("cache"),
                    program: &program,
                };
                build.run().unwrap_or_else(|e| panic!("{e}"));
                // While another thread starts a process, that one has this file open for writing for a moment.
                let ran = (0..200).find_map(|_| match Command::new(&program).output() {
                    Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                        None
                    }
                    ran => Some(ran.expect("the program runs")),
                });
                assert_eq!(ran.expect("a program that nobody writes").stdout, b"3 c\n");
            });
        }
    });
}

/// `[link.tuning]` in `mosaic.toml`: with its sources, with an archive that somebody has made, and without either.
#[test]
fn a_library_of_the_package() {
    let folder = Folder::new("links");
    let package = folder.0.join("package");
    let write = |name: &str, text: &str| {
        let path = package.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).expect("a folder");
        std::fs::write(&path, text).expect("written");
        path
    };
    write("include/tuning.h", "int tuning_pitch(int key);\n");
    let source = write(
        "src/tuning.c",
        "#include <tuning.h>\nint tuning_pitch(int key) { return 440 + key; }\n",
    );
    let main = "#include <tuning.h>\n#include <stdio.h>\nint main(void) { printf(\"%d\\n\", tuning_pitch(2)); return 0; }\n";
    let library = Library {
        lang: "c".into(),
        source: "tuning.h".into(),
        local: None,
        options: vec![("link".into(), "tuning".into())],
        file: file("main.c", main),
        has_async: false,
        span: mosaic_base::Span::default(),
    };
    let output = Output {
        libraries: vec![library],
        ..Output::default()
    };
    let options = Options::release(Target::host(), Optimize::Balanced);
    let (include, folders, sources) = (
        ["include".to_owned()],
        ["lib".to_owned()],
        ["src/tuning.c".to_owned()],
    );
    let link = Link {
        library: "tuning",
        include: &include,
        ..Link::default()
    };
    let build = |link: Link| {
        let mut links = Links::default();
        links.add(&package, &link);
        folder.build_with(&options, &[], &output, &links)
    };

    let compiled = Link {
        sources: &sources,
        ..link
    };
    build(compiled).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(folder.says(), "442\n");
    std::fs::write(&source, "int tuning_pitch(int key) { return 100 * key; }\n").expect("written");
    let again = build(compiled).unwrap();
    assert_eq!((again.compiled, folder.says().as_str()), (1, "200\n"));

    // The archive says something else, so it is seen which of them the program has.
    let made = write("made.c", "int tuning_pitch(int key) { return -key; }\n");
    let (object, archive) = (package.join("made.o"), package.join("lib/libtuning.a"));
    std::fs::create_dir_all(archive.parent().unwrap()).expect("a folder");
    let does = |command: &mut Command| assert!(command.status().expect("it runs").success());
    does(
        Command::new("cc")
            .arg("-c")
            .arg(&made)
            .arg("-o")
            .arg(&object),
    );
    does(Command::new("ar").arg("rcs").arg(&archive).arg(&object));
    let archived = Link {
        folders: &folders,
        is_static: Some(true),
        ..link
    };
    build(archived).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(folder.says(), "-2\n");

    let error = build(link).unwrap_err();
    assert!(
        matches!(error, Error::Link { ref message } if message.contains("tuning")),
        "{error}"
    );
}

#[test]
fn what_is_wrong_is_said() {
    let folder = Folder::new("wrong");
    let options = Options::release(Target::host(), Optimize::Size);
    let error = folder
        .build(
            &options,
            &[file("main.c", "int main(void) { return x; }\n")],
        )
        .unwrap_err();
    let text = error.to_string();
    assert!(
        matches!(error, Error::Compile { ref file, .. } if file == "main.c")
            && text.contains("main.c")
            && text.contains('x'),
        "{text}"
    );
    let error = folder
        .build(
            &options,
            &[file(
                "main.c",
                "void gone(void);\nint main(void) { gone(); return 0; }\n",
            )],
        )
        .unwrap_err();
    assert!(
        matches!(error, Error::Link { ref message } if message.contains("gone")),
        "{error}"
    );
}
