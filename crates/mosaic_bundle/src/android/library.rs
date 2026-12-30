//! An `.aar`: components for an app that is made in another way.

use super::dex::{compile, needed};
use super::{OLDEST, PAGE, abi, check_pages, parts, too_large};
use crate::program::{System, choose};
use crate::tool::Folder;
use crate::zip::{Pack, Zip};
use crate::{Error, File, JavaPart, Package, Program};
use mosaic_base::Ask;
use std::path::Path;

/// The view, and what it is made of. The same in every library, but each has it in a package of its own, so that an app can have two of them.
const VIEW: [(&str, &str); 6] = [
    (
        "Loop.java",
        include_str!("../../android/java/mosaic/library/Loop.java"),
    ),
    (
        "MosaicView.java",
        include_str!("../../android/java/mosaic/library/MosaicView.java"),
    ),
    (
        "Native.java",
        include_str!("../../android/java/mosaic/library/Native.java"),
    ),
    (
        "Nodes.java",
        include_str!("../../android/java/mosaic/library/Nodes.java"),
    ),
    (
        "Struct.java",
        include_str!("../../android/java/mosaic/library/Struct.java"),
    ),
    (
        "TextConnection.java",
        include_str!("../../android/java/mosaic/library/TextConnection.java"),
    ),
];

/// What goes into an `.aar`.
#[derive(Clone, Debug, Default)]
pub struct AndroidLibrary {
    /// The name by which Java loads it, and that of the file.
    pub name: String,
    /// The package of its classes: `mosaic.books`.
    pub package: String,
    /// The classes of its components, each with its name and its text.
    pub classes: Vec<(String, String)>,
    /// Files that it reads while it runs. They become assets of the app.
    pub files: Vec<File>,
    /// It sends requests, for which the app needs a permission.
    pub uses_network: bool,
    /// What it uses that people are asked about. The app needs these permissions too.
    pub asks: Vec<&'static Ask>,
    /// It reads texts aloud, for which the app has to be able to find the voices.
    pub reads_aloud: bool,
    /// Which of these it uses. It has only their classes, or without this all of them.
    pub java: Option<Vec<JavaPart>>,
}

impl AndroidLibrary {
    /// What it has of the runtime: the class that every library needs, and those for the parts that a library can use. The app shows messages itself.
    fn services(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let all = needed(self.java.as_deref()).map(|(name, text, _)| (*name, *text));
        all.filter(|(name, _)| {
            ["Devices.java", "Services.java", "Voice.java", "Web.java"].contains(name)
        })
    }

    /// Everything in Java, by the names of the files.
    fn sources(&self) -> Vec<(String, String)> {
        let package = format!("package {};", self.package);
        let ours = VIEW.into_iter().chain(self.services()).map(|(name, text)| {
            let text = text
                .replace("package mosaic.library;", &package)
                .replace("package dev.mosaic;", &package)
                .replace(
                    "loadLibrary(\"library\")",
                    &format!("loadLibrary(\"{}\")", self.name),
                );
            (name.to_owned(), text)
        });
        let own = self.classes.iter();
        ours.chain(own.map(|(name, text)| (format!("{name}.java"), text.clone())))
            .collect()
    }

    fn manifest(&self) -> String {
        let network = self.uses_network.then_some("INTERNET");
        let asked = self.asks.iter().flat_map(|ask| ask.android).copied();
        let permissions: String = (network.into_iter().chain(asked))
            .map(|name| {
                format!("    <uses-permission android:name=\"android.permission.{name}\" />\n")
            })
            .collect();
        let voices = if self.reads_aloud {
            format!(
                "    <queries><intent><action android:name=\"{}\" /></intent></queries>\n",
                super::VOICES
            )
        } else {
            String::new()
        };
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
             <manifest xmlns:android=\"http://schemas.android.com/apk/res/android\" package=\"{}\">\n    \
             <uses-sdk android:minSdkVersion=\"{OLDEST}\" />\n{permissions}{voices}</manifest>\n",
            self.package
        )
    }

    /// All files in it, with the compiled classes.
    fn contents(
        &self,
        classes: Vec<u8>,
        programs: &[&Program],
    ) -> Result<Vec<(String, Vec<u8>)>, Error> {
        // The library looks for these by their names.
        let services = self
            .services()
            .map(|(name, _)| name.trim_end_matches(".java"));
        let rules: String = ["Native"]
            .into_iter()
            .chain(services)
            .map(|class| format!("-keep class {}.{class} {{ *; }}\n", self.package))
            .collect();
        let mut all = vec![
            (
                "AndroidManifest.xml".to_owned(),
                self.manifest().into_bytes(),
            ),
            ("classes.jar".to_owned(), classes),
            // It has no resources, and this has to be there.
            ("R.txt".to_owned(), Vec::new()),
            ("proguard.txt".to_owned(), rules.into_bytes()),
        ];
        for program in programs {
            let name = format!("jni/{}/lib{}.so", abi(program.arch), self.name);
            all.push((name, program.data.clone()));
        }
        for File { name, path } in &self.files {
            let data = std::fs::read(path).map_err(|e| Error::file(path, e))?;
            all.push((format!("assets/{name}"), data));
        }
        Ok(all)
    }
}

/// Makes `<name>.aar` in the folder `out` from the library for each processor. Its Java is compiled, which needs a JDK and Android's SDK.
pub fn android_library(
    library: &AndroidLibrary,
    programs: &[Program],
    out: &Path,
) -> Result<Package, Error> {
    let programs = choose(programs, System::Android)?;
    check_pages(&programs)?;
    let folder = Folder::new()?;
    let sources = library.sources();
    let sources = sources.iter().map(|(name, text)| (&**name, &**text));
    let classes = jar(&compile(sources, &folder)?)?;
    let files = library.contents(classes, &programs)?;
    let mut zip = Zip::new();
    for (name, data) in &files {
        let pack = if name.ends_with(".so") {
            Pack::Aligned(PAGE)
        } else {
            Pack::Small
        };
        zip.add(name, data, pack);
    }
    let path = out.join(format!("{}.aar", library.name));
    crate::write(path, &zip.finish().ok_or_else(too_large)?, parts(&files))
}

/// Puts all classes in a folder into one file.
fn jar(folder: &Path) -> Result<Vec<u8>, Error> {
    let mut files = Vec::new();
    let mut work = vec![(folder.to_owned(), String::new())];
    while let Some((folder, before)) = work.pop() {
        let entries = std::fs::read_dir(&folder).map_err(|e| Error::file(&folder, e))?;
        for path in entries.flatten().map(|entry| entry.path()) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = format!("{before}{name}");
            if path.is_dir() {
                work.push((path, name + "/"));
            } else {
                let data = std::fs::read(&path).map_err(|e| Error::file(&path, e))?;
                files.push((name, data));
            }
        }
    }
    // The same input gives the same file.
    files.sort();
    let mut zip = Zip::new();
    for (name, data) in &files {
        zip.add(name, data, Pack::Small);
    }
    zip.finish().ok_or_else(too_large)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Arch;

    fn books() -> AndroidLibrary {
        AndroidLibrary {
            name: "books".to_owned(),
            package: "mosaic.books".to_owned(),
            classes: vec![(
                "ReviewView".to_owned(),
                "package mosaic.books;\n".to_owned(),
            )],
            files: Vec::new(),
            uses_network: true,
            asks: vec![Ask::of_service("microphone").unwrap()],
            reads_aloud: true,
            java: Some(vec![
                JavaPart::Devices,
                JavaPart::Requests,
                JavaPart::Speech,
            ]),
        }
    }

    #[test]
    fn every_library_has_its_own_classes() {
        let sources = books().sources();
        let names: Vec<&str> = sources.iter().map(|(name, _)| name.as_str()).collect();
        let ours = std::fs::read_dir(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("android/java/mosaic/library"),
        );
        let ours = ours
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap());
        let mut wanted: Vec<String> = ours.collect();
        wanted.sort();
        wanted.extend(
            [
                "Devices.java",
                "Services.java",
                "Voice.java",
                "Web.java",
                "ReviewView.java",
            ]
            .map(str::to_owned),
        );
        assert_eq!(names, wanted);
        for (name, text) in &sources {
            assert!(text.starts_with("package mosaic.books;\n"), "{name}");
            assert!(
                !text.contains("dev.mosaic") && !text.contains("mosaic.library"),
                "{name}"
            );
        }
        assert!(sources[2].1.contains("System.loadLibrary(\"books\");"));
    }

    #[test]
    fn what_is_in_it() {
        let program = |arch, data: &[u8]| Program {
            path: "libbooks.so".into(),
            system: System::Android,
            arch,
            oldest: None,
            data: data.to_vec(),
        };
        let (phone, simulated) = (program(Arch::Arm64, b"a"), program(Arch::X86_64, b"b"));
        let files = books()
            .contents(b"jar".to_vec(), &[&phone, &simulated])
            .unwrap();
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "AndroidManifest.xml",
                "classes.jar",
                "R.txt",
                "proguard.txt",
                "jni/arm64-v8a/libbooks.so",
                "jni/x86_64/libbooks.so"
            ]
        );
        let text = |at: usize| std::str::from_utf8(&files[at].1).unwrap();
        assert_eq!(
            text(0),
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>
<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\" package=\"mosaic.books\">
    <uses-sdk android:minSdkVersion=\"23\" />
    <uses-permission android:name=\"android.permission.INTERNET\" />
    <uses-permission android:name=\"android.permission.RECORD_AUDIO\" />
    <queries><intent><action android:name=\"android.intent.action.TTS_SERVICE\" /></intent></queries>
</manifest>
"
        );
        assert_eq!(
            text(3),
            "-keep class mosaic.books.Native { *; }\n-keep class mosaic.books.Devices { *; }\n-keep class mosaic.books.Services { *; }\n\
             -keep class mosaic.books.Voice { *; }\n-keep class mosaic.books.Web { *; }\n"
        );
    }
}
