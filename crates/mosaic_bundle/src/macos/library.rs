//! An `.xcframework`: components for an app that is made with Xcode.

use crate::tree::Tree;
use crate::xml::{Dict, Plist};
use crate::{Arch, Error, Package, System};
use std::path::{Path, PathBuf};

/// The view, which the app compiles with its own files.
const VIEW: &str = include_str!("../../ios/MosaicView.swift");

/// What an app for iOS takes in.
#[derive(Clone, Debug, Default)]
pub struct IosLibrary {
    /// The name by which Swift imports it, and that of the folder.
    pub name: String,
    /// The text of its header.
    pub header: String,
    /// What the linker of the app needs besides: `-Wl,-framework,UIKit` and `-lobjc`.
    pub needs: Vec<String>,
    /// The static library for each system and processor.
    pub archives: Vec<(System, Arch, PathBuf)>,
}

impl IosLibrary {
    /// Tells Clang and Swift about the header, and what a program with it is linked with, so that nobody has to write that into a project.
    fn module(&self) -> String {
        let needs = self.needs.iter().filter_map(|need| {
            let framework = need.strip_prefix("-Wl,-framework,");
            let framework = framework.map(|name| format!("  link framework \"{name}\"\n"));
            framework.or_else(|| Some(format!("  link \"{}\"\n", need.strip_prefix("-l")?)))
        });
        let needs: String = needs.collect();
        format!(
            "module {0} {{\n  header \"{0}.h\"\n  export *\n{needs}}}\n",
            self.name
        )
    }
}

/// Makes `<name>.xcframework` in the folder `out`, where there is none yet, and `MosaicView.swift` beside it. It needs no tools of Apple.
pub fn ios_library(library: &IosLibrary, out: &Path) -> Result<Package, Error> {
    let mut tree = Tree::default();
    let mut all = Vec::new();
    let file = format!("lib{}.a", library.name);
    for (system, arch, path) in &library.archives {
        let arch = match arch {
            Arch::X86_64 => "x86_64",
            _ => "arm64",
        };
        let is_simulated = *system == System::IosSimulator;
        let place = format!("ios-{arch}{}", if is_simulated { "-simulator" } else { "" });
        let data = std::fs::read(path).map_err(|e| Error::file(path, e))?;
        tree.file(format!("{place}/{file}"), data);
        // In a folder with the name of the module, where Clang looks too: Xcode puts the headers of all libraries together.
        let headers = format!("{place}/Headers/{}", library.name);
        tree.file(
            format!("{headers}/{}.h", library.name),
            library.header.as_str(),
        );
        tree.file(format!("{headers}/module.modulemap"), library.module());
        let mut one = Dict::new()
            .with("HeadersPath", "Headers")
            .with("LibraryIdentifier", place)
            .with("LibraryPath", file.as_str())
            .with("SupportedArchitectures", vec![arch])
            .with("SupportedPlatform", "ios");
        if is_simulated {
            one.set("SupportedPlatformVariant", "simulator");
        }
        all.push(Plist::from(one));
    }
    let info = Dict::new()
        .with("AvailableLibraries", all)
        .with("CFBundlePackageType", "XFWK")
        .with("XCFrameworkFormatVersion", "1.0");
    tree.file("Info.plist", Plist::from(info).file());
    let path = out.join(format!("{}.xcframework", library.name));
    tree.write(&path)?;
    let view = out.join("MosaicView.swift");
    let text = VIEW.replace("import library\n", &format!("import {}\n", library.name));
    std::fs::write(&view, text).map_err(|e| Error::file(&view, e))?;
    let parts = tree.parts();
    let size = parts.iter().map(|p| p.size).sum();
    Ok(Package::new(path, size, parts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::Folder;

    #[test]
    fn what_is_in_it() {
        let folder = Folder::new().unwrap();
        let archive = folder.path().join("made.a");
        std::fs::write(&archive, "!<arch>\n").unwrap();
        let library = IosLibrary {
            name: "books".to_owned(),
            header: "// books\n".to_owned(),
            needs: ["-Wl,-framework,UIKit", "-lobjc"]
                .map(str::to_owned)
                .to_vec(),
            archives: vec![
                (System::Ios, Arch::Arm64, archive.clone()),
                (System::IosSimulator, Arch::X86_64, archive),
            ],
        };
        let made = ios_library(&library, folder.path()).unwrap();
        let mut names: Vec<&str> = made.parts.iter().map(|part| part.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "Info.plist",
                "ios-arm64/Headers/books/books.h",
                "ios-arm64/Headers/books/module.modulemap",
                "ios-arm64/libbooks.a",
                "ios-x86_64-simulator/Headers/books/books.h",
                "ios-x86_64-simulator/Headers/books/module.modulemap",
                "ios-x86_64-simulator/libbooks.a",
            ]
        );
        let read = |name: &str| std::fs::read_to_string(made.path.join(name)).unwrap();
        assert_eq!(
            read("ios-arm64/Headers/books/module.modulemap"),
            "module books {\n  header \"books.h\"\n  export *\n  link framework \"UIKit\"\n  link \"objc\"\n}\n"
        );
        let info = read("Info.plist");
        let simulated = "\t\t<dict>
\t\t\t<key>HeadersPath</key>
\t\t\t<string>Headers</string>
\t\t\t<key>LibraryIdentifier</key>
\t\t\t<string>ios-x86_64-simulator</string>
\t\t\t<key>LibraryPath</key>
\t\t\t<string>libbooks.a</string>
\t\t\t<key>SupportedArchitectures</key>
\t\t\t<array>
\t\t\t\t<string>x86_64</string>
\t\t\t</array>
\t\t\t<key>SupportedPlatform</key>
\t\t\t<string>ios</string>
\t\t\t<key>SupportedPlatformVariant</key>
\t\t\t<string>simulator</string>
\t\t</dict>
";
        assert!(info.contains(simulated), "{info}");
        let view = std::fs::read_to_string(folder.path().join("MosaicView.swift")).unwrap();
        assert!(view.contains("\nimport UIKit\nimport books\n"));
    }
}
