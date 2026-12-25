//! What programs need from the system on which they run.

use crate::program::Elf;
use crate::{App, Error, Program};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Debian's packages of the libraries with which programs are linked most often.
const LIBRARIES: &[(&str, &str)] = &[
    ("libgcc_s.so.1", "libgcc-s1"),
    ("libstdc++.so.6", "libstdc++6"),
    ("libz.so.1", "zlib1g"),
    ("libX11.so.6", "libx11-6"),
    ("libxcb.so.1", "libxcb1"),
    ("libxkbcommon.so.0", "libxkbcommon0"),
    ("libwayland-client.so.0", "libwayland-client0"),
    ("libfontconfig.so.1", "libfontconfig1"),
    ("libfreetype.so.6", "libfreetype6"),
    ("libGL.so.1", "libgl1"),
    ("libEGL.so.1", "libegl1"),
    ("libasound.so.2", "libasound2t64 | libasound2"),
    ("libdbus-1.so.3", "libdbus-1-3"),
    ("libssl.so.3", "libssl3t64 | libssl3"),
    ("libcrypto.so.3", "libssl3t64 | libssl3"),
    ("libsqlite3.so.0", "libsqlite3-0"),
    ("libcurl.so.4", "libcurl4t64 | libcurl4"),
];
/// An entry of `debian_depends`: a package, and the library that is in it if it names one.
fn entry(text: &str) -> (Option<&str>, &str) {
    match text.split_once('=') {
        // Versions have a `=` too: `foo (= 1.2)`.
        Some((library, package)) if library.contains(".so") && !library.trim().contains(' ') => {
            (Some(library.trim()), package.trim())
        }
        _ => (None, text.trim()),
    }
}

pub(crate) fn package_of(text: &str) -> &str {
    entry(text).1
}

/// A library that none of the programs needs is a slip.
pub(super) fn check_entries(app: &App, needs: &[Needs]) -> Result<(), Error> {
    for library in app.debian_depends.iter().filter_map(|d| entry(d).0) {
        if !needs.iter().any(|n| n.libraries.contains_key(library)) {
            let why = format!("names {library}, which the program doesn't need from the system");
            return Err(Error::invalid("debian_depends", &why));
        }
    }
    Ok(())
}

/// The package that the app names for a library.
fn by_hand<'a>(app: &'a App, library: &str) -> Option<&'a str> {
    let mut entries = app.debian_depends.iter().map(|d| entry(d));
    entries.find(|e| e.0 == Some(library)).map(|e| e.1)
}

/// The package that has this version of a library, and since when. `None` when all have it that are still in use. For a version that isn't
/// known, nobody can say on which systems the program starts.
#[allow(clippy::type_complexity)]
fn since(version: &str) -> Option<Option<(&'static str, (u32, u32))>> {
    let (library, version) = version.split_once('_')?;
    let mut numbers = version.split('.').map_while(|n| n.parse().ok());
    let (first, second) = (numbers.next(), numbers.next());
    let third: u32 = numbers.next().unwrap_or(0);
    // GCC's manual has both lists, in "ABI Policy and Guidelines".
    Some(match (library, first, second) {
        ("GLIBC", Some(major), Some(minor)) => Some(("libc6", (major, minor))),
        ("GLIBC", ..) => match version {
            "PRIVATE" => None,
            // Relocations in a shorter form, which older ones can't read.
            "ABI_DT_RELR" => Some(("libc6", (2, 36))),
            _ => return None,
        },
        ("GLIBCXX", Some(3), Some(4)) => {
            let gcc = match third {
                ..29 => return Some(None),
                29 => (11, 0),
                30 => (12, 0),
                31 => (13, 0),
                32 => (13, 1),
                33 => (14, 0),
                34 => (15, 0),
                _ => return None,
            };
            Some(("libstdc++6", gcc))
        }
        ("CXXABI", Some(1), Some(3)) => {
            let gcc = match third {
                ..13 => return Some(None),
                13 => (11, 0),
                14 => (13, 0),
                15 => (14, 0),
                16 => (15, 0),
                17 => (16, 0),
                _ => return None,
            };
            Some(("libstdc++6", gcc))
        }
        ("GLIBCXX" | "CXXABI", Some(_), _) => return None,
        // The library of GCC itself counts like GCC.
        ("GCC", Some(major @ 11..), _) => Some(("libgcc-s1", (major, 0))),
        _ => None,
    })
}

/// What the program and the programs and libraries among its files need.
pub(super) struct Needs<'a> {
    /// Libraries that have to be there, each with the file that is linked with it.
    libraries: BTreeMap<String, &'a Path>,
    /// The versions that they have to have, each with the library and the file.
    versions: BTreeMap<String, (String, &'a Path)>,
    /// A program for systems with another library than glibc.
    musl: Option<&'a Path>,
}

/// They are in the package that every system has.
fn is_glibc(library: &str) -> bool {
    library.starts_with("ld-linux")
        || [
            "libc.so.6",
            "libm.so.6",
            "libdl.so.2",
            "libpthread.so.0",
            "librt.so.1",
            "libresolv.so.2",
            "libutil.so.1",
            "libanl.so.1",
            "libmvec.so.1",
            "libnsl.so.1",
            "libthread_db.so.1",
        ]
        .contains(&library)
}

/// The path that an entry of a list of folders means, for a file in this folder of the package. Only what begins at the file itself can lead
/// into the package.
fn inside(folder: &str, entry: &str, library: &str) -> Option<String> {
    let rest = entry
        .strip_prefix("$ORIGIN")
        .or_else(|| entry.strip_prefix("${ORIGIN}"))?;
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    parts.push(library);
    Some(parts.join("/"))
}

impl<'a> Needs<'a> {
    pub fn new(
        app: &'a App,
        files: &[(&str, Vec<u8>)],
        program: &'a Program,
    ) -> Result<Needs<'a>, Error> {
        let mut needs = Needs {
            libraries: BTreeMap::new(),
            versions: BTreeMap::new(),
            musl: None,
        };
        let main = Elf::new(&program.data).and_then(|e| e.needs());
        let main = main.ok_or_else(|| Error::program(&program.path, "is damaged"))?;
        let names: BTreeSet<&str> = files.iter().map(|f| f.0).collect();
        let has = |folder: &str, search: &[String], library: &str| {
            let mut paths = search.iter().filter_map(|s| inside(folder, s, library));
            paths.any(|p| names.contains(p.as_str()))
        };
        // Its libraries are there when others ask for them.
        let loaded: BTreeSet<&str> = main.libraries.iter().map(|l| l.as_str()).collect();
        let is_loaded = |l: &str| loaded.contains(l) && has("", &main.search, l);

        let others = files
            .iter()
            .zip(&app.files)
            .filter_map(|((name, data), file)| {
                let elf = Elf::new(data)?;
                // Files for another processor or system are only data here.
                let fits = elf.arch == Some(program.arch) && !elf.is_android();
                let links = elf.needs().filter(|_| fits)?;
                let folder = name.rsplit_once('/').map_or("", |n| n.0);
                Some((folder, &*file.path, links))
            });
        let others: Vec<_> = others.collect();
        let all = others
            .iter()
            .map(|(folder, path, links)| (*folder, *path, links));
        for (folder, path, links) in all.chain([("", &*program.path, &main)]) {
            let is_own = |library: &str| {
                has(folder, &links.search, library) || links.starter.is_none() && is_loaded(library)
            };
            if links
                .starter
                .as_ref()
                .is_some_and(|s| s.contains("/ld-musl-"))
            {
                needs.musl = Some(path);
            }
            for library in &links.libraries {
                if is_glibc(library) || is_own(library) {
                    continue;
                }
                let is_named = |n: &&&str| n.rsplit('/').next() == Some(library);
                if let Some(name) = names.iter().find(is_named)
                    && by_hand(app, library).is_none()
                {
                    let folder = name.rsplit_once('/').map_or("", |n| n.0);
                    let why = format!(
                        "is linked with {library} and won't find it, although it is in `files` as `{name}`. Link it with \
                         `-Wl,-rpath,'$ORIGIN/…'`, the way from its own folder to `/{folder}`"
                    );
                    return Err(Error::program(path, why));
                }
                needs.libraries.insert(library.clone(), path);
            }
            for (library, version) in &links.versions {
                if !is_own(library) {
                    let version = version.clone();
                    needs.versions.insert(version, (library.clone(), path));
                }
            }
        }
        Ok(needs)
    }

    /// The packages of Debian with all of that, and since which version. `libc6` is always the first.
    fn packages(&self, only: &str) -> Result<BTreeMap<&'static str, (u32, u32)>, Error> {
        let mut oldest = BTreeMap::new();
        for (version, (library, path)) in &self.versions {
            if !version.starts_with(only) {
                continue;
            }
            let since = since(version).ok_or_else(|| {
                let why = format!(
                    "needs {version} of {library}, which is newer than what Mosaic knows. Build it on an older system"
                );
                Error::program(path, why)
            })?;
            if let Some((package, version)) = since {
                let known = oldest.entry(package).or_insert(version);
                *known = version.max(*known);
            }
        }
        Ok(oldest)
    }

    /// The oldest version of glibc with which all of it starts.
    pub fn glibc(&self) -> Result<Option<(u32, u32)>, Error> {
        Ok(self.packages("GLIBC_")?.get("libc6").copied())
    }

    pub fn libraries(&self) -> Vec<String> {
        self.libraries.keys().cloned().collect()
    }

    /// The field `Depends`.
    pub fn depends(&self, app: &App) -> Result<Vec<String>, Error> {
        if let Some(path) = self.musl {
            let why = "is linked with musl, which Debian and Ubuntu don't have and which can't load their libraries. Build it for glibc, \
                       `…-linux-gnu`, or statically if it has no window";
            return Err(Error::program(path, why));
        }
        let mut depends = Vec::new();
        let oldest = self.packages("")?;
        if let Some((major, minor)) = oldest.get("libc6") {
            depends.push(format!("libc6 (>= {major}.{minor})"));
        }
        for (library, path) in &self.libraries {
            let known = || LIBRARIES.iter().find(|l| l.0 == library).map(|l| l.1);
            let Some(package) = by_hand(app, library).or_else(known) else {
                let why = format!(
                    "is linked with {library}. Name the package of Debian that has it in `debian_depends`: `{library}=…`"
                );
                return Err(Error::program(path, why));
            };
            depends.push(match oldest.get(package) {
                Some((major, 0)) => format!("{package} (>= {major})"),
                Some((major, minor)) => format!("{package} (>= {major}.{minor})"),
                None => package.to_owned(),
            });
        }
        let others = app.debian_depends.iter().map(|d| entry(d));
        depends.extend(others.filter(|e| e.0.is_none()).map(|e| e.1.to_owned()));
        let mut known = BTreeSet::new();
        depends.retain(|d| known.insert(d.clone()));
        Ok(depends)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::sample::Sample;
    use crate::{Arch, File, System};

    /// Gives the needs of a program with these files to a function.
    fn with_files<T>(
        app: &App,
        sample: Sample,
        files: &[(&str, Sample)],
        then: impl FnOnce(Result<Needs, Error>) -> Result<T, Error>,
    ) -> Result<T, String> {
        let program = Program {
            path: "program".into(),
            system: System::Linux,
            arch: Arch::X86_64,
            oldest: None,
            data: sample.file(),
        };
        let files: Vec<_> = files.iter().map(|(n, s)| (*n, s.file())).collect();
        let app = App {
            files: files
                .iter()
                .map(|(name, _)| File {
                    name: (*name).to_owned(),
                    path: name.into(),
                })
                .collect(),
            ..app.clone()
        };
        then(Needs::new(&app, &files, &program)).map_err(|e| e.to_string())
    }

    /// The field `Depends` of the package, or why there is none.
    fn depends_with(app: &App, sample: Sample, files: &[(&str, Sample)]) -> Result<String, String> {
        with_files(app, sample, files, |n| {
            let needs = [n?];
            check_entries(app, &needs)?;
            Ok(needs[0].depends(app)?.join(", "))
        })
    }

    fn depends_of(app: &App, sample: Sample) -> Result<String, String> {
        depends_with(app, sample, &[])
    }

    #[test]
    fn files_have_needs_too() {
        let app = App::new("Time", "com.example.time", "1");
        let program = || Sample {
            libraries: &["libc.so.6"],
            versions: &[("libc.so.6", "GLIBC_2.34")],
            starter: "/lib64/ld-linux-x86-64.so.2",
            ..Sample::default()
        };
        let helper = || Sample {
            libraries: &["libc.so.6", "libfoo.so.1"],
            versions: &[("libc.so.6", "GLIBC_2.39")],
            ..program()
        };
        let needs = |files: &[(&str, Sample)]| {
            with_files(&app, program(), files, |n| {
                let n = n?;
                Ok((n.glibc()?, n.libraries()))
            })
        };
        assert_eq!(needs(&[]), Ok((Some((2, 34)), vec![])));
        let foo = vec!["libfoo.so.1".to_owned()];
        assert_eq!(needs(&[("bin/helper", helper())]), Ok((Some((2, 39)), foo)));
        let why = depends_with(&app, program(), &[("bin/helper", helper())]).unwrap_err();
        assert!(
            why.contains("helper") && why.contains("libfoo.so.1"),
            "{why}"
        );
        // For another processor.
        let mut data = helper().file();
        data[18] = 183;
        let files = [("helper", data)];
        let app = App {
            files: vec![File {
                name: "helper".into(),
                path: "helper".into(),
            }],
            ..app
        };
        let program = Program {
            path: "program".into(),
            system: System::Linux,
            arch: Arch::X86_64,
            oldest: None,
            data: program().file(),
        };
        let needs = Needs::new(&app, &files, &program).unwrap();
        assert_eq!(needs.glibc().unwrap(), Some((2, 34)));
    }

    #[test]
    fn debian_cannot_start_programs_for_musl() {
        let app = App::new("Time", "com.example.time", "1");
        let program = || Sample {
            libraries: &["libc.so"],
            starter: "/lib/ld-musl-x86_64.so.1",
            ..Sample::default()
        };
        let why = depends_of(&app, program()).unwrap_err();
        assert!(why.contains("musl"), "{why}");
        // Alpine can start it, so it is no error for an AppImage.
        let libraries = with_files(&app, program(), &[], |n| Ok(n?.libraries()));
        assert_eq!(libraries, Ok(vec!["libc.so".to_owned()]));
        assert_eq!(depends_of(&app, Sample::default()), Ok(String::new()));
    }

    #[test]
    fn own_libraries_have_to_be_found() {
        let app = App::new("Time", "com.example.time", "1");
        let make = |search, library: Sample| {
            let program = Sample {
                libraries: &["libmine.so.1", "libresolv.so.2"],
                versions: &[("libmine.so.1", "MINE_1"), ("libc.so.6", "GLIBC_2.34")],
                search,
                ..Sample::default()
            };
            depends_with(&app, program, &[("lib/libmine.so.1", library)])
        };
        for search in ["$ORIGIN/lib", "/opt:${ORIGIN}/./x/../lib/"] {
            assert_eq!(
                make(search, Sample::default()),
                Ok("libc6 (>= 2.34)".into())
            );
        }
        for search in ["", "$ORIGIN", "/lib", "lib"] {
            let why = make(search, Sample::default()).unwrap_err();
            assert!(
                why.contains("-rpath") && why.contains("libmine.so.1"),
                "{why}"
            );
        }
        let library = Sample {
            libraries: &["libnsl.so.2", "libmine.so.1"],
            ..Sample::default()
        };
        let why = make("$ORIGIN/lib", library).unwrap_err();
        assert!(why.contains("libnsl.so.2"), "{why}");
    }

    #[test]
    fn versions_of_libraries_become_versions_of_packages() {
        let app = App::new("Time", "com.example.time", "1");
        let cpp = "libstdc++.so.6";
        let with = |versions: &[&str]| {
            let versions = versions.iter().map(|v| (cpp, *v));
            let versions: Vec<_> = versions.chain([("libc.so.6", "GLIBC_2.34")]).collect();
            let sample = Sample {
                libraries: &["libc.so.6", cpp, "libgcc_s.so.1"],
                versions: &versions,
                ..Sample::default()
            };
            depends_of(&app, sample)
        };
        for (versions, cpp, gcc) in [
            (
                &["GLIBCXX_3.4.32", "GLIBCXX_3.4.9", "CXXABI_1.3.13"][..],
                " (>= 13.1)",
                "",
            ),
            (&["GLIBCXX_3.4.28", "CXXABI_1.3.12", "GCC_3.0"], "", ""),
            (&["GLIBCXX_3.4", "CXXABI_1.3.15"], " (>= 14)", ""),
            (
                &["GLIBCXX_3.4.30", "CXXABI_FLOAT128", "GCC_12.0.0"],
                " (>= 12)",
                " (>= 12)",
            ),
        ] {
            let wanted = format!("libc6 (>= 2.34), libgcc-s1{gcc}, libstdc++6{cpp}");
            assert_eq!(with(versions), Ok(wanted), "{versions:?}");
        }
        for version in ["GLIBCXX_3.4.99", "CXXABI_1.3.99", "GLIBCXX_4.0"] {
            let why = with(&[version]).unwrap_err();
            assert!(why.contains(version), "{why}");
        }
    }

    #[test]
    fn names_of_versions_without_a_number_count_too() {
        let app = App::new("Time", "com.example.time", "1");
        let with = |versions: &[&str]| {
            let versions: Vec<_> = versions.iter().map(|v| ("libc.so.6", *v)).collect();
            let sample = Sample {
                versions: &versions,
                ..Sample::default()
            };
            depends_of(&app, sample)
        };
        let relr = "GLIBC_ABI_DT_RELR";
        assert_eq!(with(&["GLIBC_2.34", relr]), Ok("libc6 (>= 2.36)".into()));
        assert_eq!(with(&["GLIBC_2.39", relr]), Ok("libc6 (>= 2.39)".into()));
        assert_eq!(
            with(&["GLIBC_2.2.5", "GLIBC_PRIVATE"]),
            Ok("libc6 (>= 2.2)".into())
        );
        let why = with(&["GLIBC_2.34", "GLIBC_ABI_SOMETHING"]).unwrap_err();
        assert!(why.contains("GLIBC_ABI_SOMETHING"), "{why}");
    }

    #[test]
    fn a_table_that_does_not_end_is_left() {
        let sample = Sample {
            libraries: &["libc.so.6"],
            versions: &[("libc.so.6", "GLIBC_2.34")],
            ..Sample::default()
        };
        let mut data = sample.file();
        // The number of tables, of which each says that there is no next one.
        let count = [&0x6fff_ffffu64.to_le_bytes()[..], &1u64.to_le_bytes()].concat();
        let at = data.windows(16).position(|w| w == count).unwrap();
        data[at + 8..at + 16].fill(0xff);
        let next = 64 + 3 * 56 + 12;
        data[next..next + 4].fill(0);
        let needs = Elf::new(&data).unwrap().needs().unwrap();
        assert_eq!(needs.versions.len(), 1);
    }

    #[test]
    fn an_unknown_library_needs_a_package_of_its_own() {
        let mut app = App::new("Time", "com.example.time", "1");
        let mut with = |entries: &[&str]| {
            app.debian_depends = entries.iter().map(|e| (*e).to_owned()).collect();
            let sample = Sample {
                libraries: &["libfoo.so.1", "libssl.so.3", "libcrypto.so.3"],
                ..Sample::default()
            };
            depends_of(&app, sample)
        };
        let ssl = "libssl3t64 | libssl3";
        for entries in [&[][..], &["xdg-utils"]] {
            let why = with(entries).unwrap_err();
            assert!(why.contains("`libfoo.so.1=…`"), "{why}");
        }
        let foo = "libfoo.so.1=libfoo1 | libfoo1t64";
        assert_eq!(with(&[foo]), Ok(format!("{ssl}, libfoo1 | libfoo1t64")));
        assert_eq!(
            with(&[foo, "foo (= 1.2)", ssl, "foo (= 1.2)"]),
            Ok(format!("{ssl}, libfoo1 | libfoo1t64, foo (= 1.2)"))
        );
        let why = with(&[foo, "libbar.so.2=libbar2"]).unwrap_err();
        assert!(why.contains("libbar.so.2"), "{why}");
    }
}
