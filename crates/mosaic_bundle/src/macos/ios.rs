//! A project for Xcode around a finished program. Only Xcode can sign for iPhones and give apps to the store, so it makes the `.ipa`.

use super::{common_info, declaration, document, oldest, reasons_in_languages, sign, type_id};
use crate::icon::Icon;
use crate::tree::Tree;
use crate::xml::{Dict, Plist};
use crate::{App, Error, FileType, Package, Program, System};
use std::collections::BTreeSet;
use std::path::Path;

pub(crate) fn ios_project(
    app: &App,
    programs: &[&Program],
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let mut tree = Tree::default();
    let mut platforms = Vec::new();
    for (system, platform) in [
        (System::Ios, "iphoneos"),
        (System::IosSimulator, "iphonesimulator"),
    ] {
        let these = programs.iter().filter(|p| p.system == system);
        let these: Vec<_> = these.map(|p| (p.arch, p.data.clone())).collect();
        if !these.is_empty() {
            let path = format!("Programs/{platform}/{}", app.command);
            tree.program(path, sign::universal(these));
            platforms.push(platform);
        }
    }
    // The project has one version for both, and that of the simulators doesn't count when there is a program for devices.
    let has_device = programs.iter().any(|p| p.system == System::Ios);
    let these = programs.iter().copied();
    let these = these.filter(|p| !has_device || p.system == System::Ios);
    let oldest = oldest(these, (14, 0));

    let icon = Icon::new(app)?;
    if let Some(icon) = &icon {
        let author = r#""info": { "author": "xcode", "version": 1 }"#;
        tree.file("Assets.xcassets/Contents.json", format!("{{ {author} }}\n"));
        let folder = "Assets.xcassets/AppIcon.appiconset";
        tree.file(format!("{folder}/AppIcon.png"), icon.opaque_png(1024)?);
        let image = r#"{ "filename": "AppIcon.png", "idiom": "universal", "platform": "ios", "size": "1024x1024" }"#;
        tree.file(
            format!("{folder}/Contents.json"),
            format!("{{\n  \"images\": [{image}],\n  {author}\n}}\n"),
        );
    }
    tree.file(
        "Files/PrivacyInfo.xcprivacy",
        privacy(reads_clock(programs)),
    );
    // An app that collects something, or uses more functions that need a reason, brings its own file with this name.
    for (name, data) in app.read_files()? {
        tree.file(format!("Files/{name}"), data);
    }
    for (name, data) in reasons_in_languages(app) {
        tree.file(format!("Files/{name}"), data);
    }
    let licenses = app.licenses();
    if !licenses.is_empty() {
        tree.file("Files/Licenses.txt", licenses);
    }
    tree.file("Info.plist", Plist::from(info(app)).file());
    // Xcode wants to know how the `.ipa` is used. This is for TestFlight and the store, and the comment in the project says how to say it.
    let export = Dict::new()
        .with("method", "app-store-connect")
        .with("destination", "export");
    tree.file("ExportOptions.plist", Plist::from(export).file());
    let name = app.file_name();
    tree.file(
        format!("{name}.xcodeproj/project.pbxproj"),
        project(app, &platforms, oldest, icon.is_some()),
    );

    let path = out.join(format!("{name}-ios"));
    super::project::write(&path, &mut tree)?;
    let parts = tree.parts();
    let size = parts.iter().map(|p| p.size).sum();
    Ok(vec![Package::new(path, size, parts)])
}

/// What says in a program for the simulator which app it is, as the names of sections in `__TEXT` and what is in them. Without it, the keychain
/// there refuses everything ("A required entitlement isn't present"). On devices the signature says it. The simulator doesn't look at that, but
/// at what Xcode has the linker put into the program, and Xcode doesn't link this one.
pub fn simulated_rights(id: &str) -> [(&'static str, Vec<u8>); 2] {
    let key = "application-identifier";
    let list = Plist::from(Dict::new().with(key, id)).file();
    // The same in DER, which newer systems read: a version, and a list of pairs.
    let pair = [der(0x0c, key.as_bytes()), der(0x0c, id.as_bytes())].concat();
    let all = [vec![2, 1, 1], der(0xb0, &der(0x30, &pair))].concat();
    [("__entitlements", list), ("__ents_der", der(0x70, &all))]
}

/// A value in DER, with its kind and its length before it.
fn der(kind: u8, value: &[u8]) -> Vec<u8> {
    let length = value.len().to_be_bytes();
    let length = &length[value.len().leading_zeros() as usize / 8..];
    let mut out = vec![kind];
    if value.len() >= 0x80 {
        out.push(0x80 | length.len() as u8);
    }
    out.extend(if value.is_empty() { &[0] } else { length });
    out.extend(value);
    out
}

/// By endings, as Apple's systems know them.
const TYPES: &[(&str, &str)] = &[
    ("csv", "public.comma-separated-values-text"),
    ("docx", "org.openxmlformats.wordprocessingml.document"),
    ("epub", "org.idpf.epub-container"),
    ("gif", "com.compuserve.gif"),
    ("heic", "public.heic"),
    ("htm", "public.html"),
    ("html", "public.html"),
    ("ics", "com.apple.ical.ics"),
    ("jpeg", "public.jpeg"),
    ("jpg", "public.jpeg"),
    ("json", "public.json"),
    ("m4a", "com.apple.m4a-audio"),
    ("markdown", "net.daringfireball.markdown"),
    ("md", "net.daringfireball.markdown"),
    ("mov", "com.apple.quicktime-movie"),
    ("mp3", "public.mp3"),
    ("mp4", "public.mpeg-4"),
    ("pdf", "com.adobe.pdf"),
    ("png", "public.png"),
    ("pptx", "org.openxmlformats.presentationml.presentation"),
    ("rtf", "public.rtf"),
    ("svg", "public.svg-image"),
    ("tsv", "public.tab-separated-values-text"),
    ("txt", "public.plain-text"),
    ("vcf", "public.vcard"),
    ("wav", "com.microsoft.waveform-audio"),
    ("webp", "org.webmproject.webp"),
    ("xlsx", "org.openxmlformats.spreadsheetml.sheet"),
    ("xml", "public.xml"),
    ("zip", "public.zip-archive"),
];

/// iOS doesn't look at the endings of files, only at identifiers. These are of a kind of file that others have invented, each with its endings.
fn identifiers(app: &App, kind: &FileType) -> Vec<(String, Vec<String>)> {
    if !kind.identifier.is_empty() {
        return vec![(kind.identifier.clone(), kind.extensions.clone())];
    }
    let mut all: Vec<(String, Vec<String>)> = Vec::new();
    for extension in &kind.extensions {
        let lower = extension.to_ascii_lowercase();
        let id = match TYPES.iter().find(|t| t.0 == lower) {
            Some((_, id)) => (*id).to_owned(),
            None => format!("{}.{lower}", app.id),
        };
        match all.iter_mut().find(|a| a.0 == id) {
            Some((_, extensions)) => extensions.push(extension.clone()),
            None => all.push((id, vec![extension.clone()])),
        }
    }
    all
}

/// Beginnings of identifiers that are part of every iOS. Others may be.
const SYSTEM: [&str; 5] = [
    "public.",
    "com.apple.",
    "com.adobe.pdf",
    "com.compuserve.gif",
    "com.microsoft.waveform-audio",
];

/// What the app opens, said with identifiers, and what the system has to learn for that. macOS doesn't get this, because there identifiers would
/// count more than the endings, which work.
fn documents(app: &App) -> [Vec<Plist>; 2] {
    let mut imported: Vec<Plist> = Vec::new();
    let mut known = BTreeSet::new();
    let documents = |kind: &FileType| {
        let mut ids = vec![type_id(app, kind)];
        if !kind.is_own {
            let all = identifiers(app, kind);
            ids = all.iter().map(|a| a.0.clone()).collect();
            for (id, extensions) in all {
                // When the system or another app knows it better, that counts.
                let is_known = SYSTEM.iter().any(|s| id.starts_with(s));
                if !is_known && known.insert(id.clone()) {
                    imported.push(declaration(kind, &id, &extensions).into());
                }
            }
        }
        Plist::from(document(kind).with("LSItemContentTypes", ids))
    };
    let documents = app.file_types.iter().map(documents).collect();
    [documents, imported]
}

fn info(app: &App) -> Dict {
    let up = "UIInterfaceOrientationPortrait";
    let left = "UIInterfaceOrientationLandscapeLeft";
    let right = "UIInterfaceOrientationLandscapeRight";
    let down = "UIInterfaceOrientationPortraitUpsideDown";
    let scenes = Dict::new().with("UIApplicationSupportsMultipleScenes", false);
    let [documents, imported] = documents(app);
    let mut info = common_info(app, documents)
        .with("LSRequiresIPhoneOS", true)
        .with("CADisableMinimumFrameDurationOnPhone", true)
        .with("UIApplicationSupportsIndirectInputEvents", true)
        .with("UIApplicationSceneManifest", scenes)
        .with("UILaunchScreen", Dict::new())
        .with("UISupportedInterfaceOrientations", vec![up, left, right])
        // Without all four, iPads scale a window that is made smaller.
        .with(
            "UISupportedInterfaceOrientations~ipad",
            vec![up, down, left, right],
        );
    if app.plays_in_background {
        info.set("UIBackgroundModes", vec!["audio"]);
    }
    if !app.file_types.is_empty() {
        info.set("LSSupportsOpeningDocumentsInPlace", true);
    }
    if !imported.is_empty() {
        info.set("UTImportedTypeDeclarations", imported);
    }
    info
}

/// Why the program uses some functions of the system, which Apple's store wants to know. Of those on Apple's list, what Mosaic puts into a
/// program only calls `stat` and its relatives, and `mach_absolute_time` where something is played:
/// https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api
///
/// What the app collects isn't known here, so nothing is said about it.
pub(super) fn privacy(reads_clock: bool) -> Vec<u8> {
    let entry = |category: &str, reasons: Vec<&str>| {
        let category = format!("NSPrivacyAccessedAPICategory{category}");
        let entry = Dict::new().with("NSPrivacyAccessedAPIType", category);
        Plist::from(entry.with("NSPrivacyAccessedAPITypeReasons", reasons))
    };
    // For files in the space of the app, and for files that the user has chosen.
    let mut entries = vec![entry("FileTimestamp", vec!["C617.1", "3B52.1"])];
    if reads_clock {
        // For the time between events in the app: how long a sound takes to the speaker.
        entries.push(entry("SystemBootTime", vec!["35F9.1"]));
    }
    let all = Dict::new().with("NSPrivacyAccessedAPITypes", entries);
    Plist::from(all).file()
}

/// Whether one of them calls `mach_absolute_time`: a program has the names of the functions that it takes from the system.
fn reads_clock(programs: &[&Program]) -> bool {
    let clock = b"_mach_absolute_time\0";
    let mut all = programs.iter().map(|program| &program.data);
    all.any(|data| data.windows(clock.len()).any(|name| name == clock))
}

/// Text in the format of project files.
fn quote(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", text.replace('\n', "\\n"))
}

fn project(app: &App, platforms: &[&str], (major, minor): (u32, u32), has_icon: bool) -> String {
    let name = quote(&app.file_name());
    let product = quote(&(app.file_name() + ".app"));
    let script = quote(
        "set -e\n\
         program=\"$SRCROOT/Programs/$PLATFORM_NAME/$EXECUTABLE_NAME\"\n\
         if [ ! -f \"$program\" ]; then\n\
         \x20 echo \"error: there is no program for $PLATFORM_NAME in this project\"\n\
         \x20 exit 1\n\
         fi\n\
         mkdir -p \"$TARGET_BUILD_DIR/$EXECUTABLE_FOLDER_PATH\"\n\
         cp \"$program\" \"$TARGET_BUILD_DIR/$EXECUTABLE_PATH\"\n\
         if [ -d \"$SRCROOT/Files\" ]; then\n\
         \x20 cp -R \"$SRCROOT/Files/\" \"$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH/\"\n\
         fi\n",
    );
    let id = quote(&app.id);
    let command = quote(&app.command);
    let version = &app.version;
    let build = app.build;
    let platforms = quote(&platforms.join(" "));
    let language = quote(&app.languages[0]);
    let mut regions: Vec<String> = app.languages.iter().map(|l| quote(l)).collect();
    regions.push("Base".to_owned());
    let regions = regions.join(", ");
    let icon = match has_icon {
        true => "\n\t\t\t\tASSETCATALOG_COMPILER_APPICON_NAME = AppIcon;",
        false => "",
    };
    let (asset_file, asset_use, asset_member) = match has_icon {
        true => (
            "\n\t\tA00000000000000000000004 = { isa = PBXFileReference; lastKnownFileType = folder.assetcatalog; path = Assets.xcassets; sourceTree = \"<group>\"; };",
            "\n\t\tA00000000000000000000005 = { isa = PBXBuildFile; fileRef = A00000000000000000000004; };",
            "A00000000000000000000005",
        ),
        false => ("", "", ""),
    };
    let asset_child = if has_icon {
        "A00000000000000000000004, "
    } else {
        ""
    };
    format!(
        r#"// !$*UTF8*$!
{{
	/* The program in this project is finished. `mosaic build` replaces the files that it has made here, and stops when one of them was changed.
	   So give it your team like this. To make an .ipa:

	   xcodebuild archive -project {name}.xcodeproj -scheme {name} -destination generic/platform=iOS \
	     -archivePath ../App.xcarchive -allowProvisioningUpdates DEVELOPMENT_TEAM="$TEAM"
	   xcodebuild -exportArchive -archivePath ../App.xcarchive -exportOptionsPlist ExportOptions.plist -exportPath .. \
	     -allowProvisioningUpdates
	*/
	archiveVersion = 1;
	classes = {{ }};
	objectVersion = 56;
	objects = {{
		A00000000000000000000001 = {{
			isa = PBXProject;
			attributes = {{ BuildIndependentTargetsInParallel = 1; LastUpgradeCheck = 1600; }};
			buildConfigurationList = A00000000000000000000010;
			compatibilityVersion = "Xcode 14.0";
			developmentRegion = {language};
			hasScannedForEncodings = 0;
			knownRegions = ( {regions} );
			mainGroup = A00000000000000000000002;
			productRefGroup = A00000000000000000000002;
			projectDirPath = "";
			projectRoot = "";
			targets = ( A00000000000000000000007 );
		}};
		A00000000000000000000002 = {{ isa = PBXGroup; children = ( {asset_child}A00000000000000000000003, A00000000000000000000006 ); sourceTree = "<group>"; }};
		A00000000000000000000003 = {{ isa = PBXFileReference; lastKnownFileType = text.plist.xml; path = Info.plist; sourceTree = "<group>"; }};{asset_file}{asset_use}
		A00000000000000000000006 = {{ isa = PBXFileReference; explicitFileType = wrapper.application; includeInIndex = 0; path = {product}; sourceTree = BUILT_PRODUCTS_DIR; }};
		A00000000000000000000007 = {{
			isa = PBXNativeTarget;
			buildConfigurationList = A00000000000000000000011;
			buildPhases = ( A00000000000000000000008, A00000000000000000000009 );
			buildRules = ( );
			dependencies = ( );
			name = {name};
			productName = {name};
			productReference = A00000000000000000000006;
			productType = "com.apple.product-type.application";
		}};
		A00000000000000000000008 = {{ isa = PBXResourcesBuildPhase; buildActionMask = 2147483647; files = ( {asset_member} ); runOnlyForDeploymentPostprocessing = 0; }};
		A00000000000000000000009 = {{
			isa = PBXShellScriptBuildPhase;
			alwaysOutOfDate = 1;
			buildActionMask = 2147483647;
			files = ( );
			inputPaths = ( );
			name = "Copy the finished program";
			outputPaths = ( "$(TARGET_BUILD_DIR)/$(EXECUTABLE_PATH)" );
			runOnlyForDeploymentPostprocessing = 0;
			shellPath = /bin/sh;
			shellScript = {script};
		}};
		A00000000000000000000010 = {{ isa = XCConfigurationList; buildConfigurations = ( A00000000000000000000012 ); defaultConfigurationIsVisible = 0; defaultConfigurationName = Release; }};
		A00000000000000000000011 = {{ isa = XCConfigurationList; buildConfigurations = ( A00000000000000000000013 ); defaultConfigurationIsVisible = 0; defaultConfigurationName = Release; }};
		A00000000000000000000012 = {{
			isa = XCBuildConfiguration;
			name = Release;
			buildSettings = {{
				IPHONEOS_DEPLOYMENT_TARGET = {major}.{minor};
				ALWAYS_SEARCH_USER_PATHS = NO;
				SDKROOT = iphoneos;
				SUPPORTED_PLATFORMS = {platforms};
				TARGETED_DEVICE_FAMILY = "1,2";
				VALIDATE_PRODUCT = YES;
			}};
		}};
		A00000000000000000000013 = {{
			isa = XCBuildConfiguration;
			name = Release;
			buildSettings = {{{icon}
				CODE_SIGN_STYLE = Automatic;
				CURRENT_PROJECT_VERSION = {build};
				DEBUG_INFORMATION_FORMAT = dwarf;
				ENABLE_USER_SCRIPT_SANDBOXING = NO;
				EXECUTABLE_NAME = {command};
				GENERATE_INFOPLIST_FILE = NO;
				INFOPLIST_FILE = Info.plist;
				MARKETING_VERSION = {version};
				PRODUCT_BUNDLE_IDENTIFIER = {id};
				PRODUCT_NAME = {name};
				STRIP_INSTALLED_PRODUCT = NO;
			}};
		}};
	}};
	rootObject = A00000000000000000000001;
}}
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_reads_the_clock_says_why() {
        for (names, reads) in [
            ("_stat\0_mach_absolute_time\0", true),
            ("_stat\0_mach_absolute_time_of\0", false),
        ] {
            let program = Program {
                path: "a".into(),
                system: System::Ios,
                arch: crate::Arch::Arm64,
                oldest: None,
                data: names.into(),
            };
            let text = String::from_utf8(privacy(reads_clock(&[&program]))).unwrap();
            assert!(text.contains("CategoryFileTimestamp") && text.contains("3B52.1"));
            assert_eq!(text.contains("CategorySystemBootTime"), reads);
            assert_eq!(text.contains("35F9.1"), reads);
        }
    }

    #[test]
    fn what_plays_in_the_background_says_so() {
        for plays_in_background in [false, true] {
            let app = App {
                plays_in_background,
                ..App::new("A", "org.example.a", "1")
            };
            let text = String::from_utf8(Plist::from(info(&app)).file()).unwrap();
            assert_eq!(text.contains("UIBackgroundModes"), plays_in_background);
            assert_eq!(text.contains("<string>audio</string>"), plays_in_background);
        }
    }

    #[test]
    fn the_simulator_is_told_which_app_it_is() {
        let [(_, list), (_, short)] = simulated_rights("org.example.a");
        let list = String::from_utf8(list).unwrap();
        assert!(
            list.contains("<key>application-identifier</key>\n\t<string>org.example.a</string>")
        );
        let pair = b"\x0c\x16application-identifier\x0c\x0dorg.example.a";
        let wanted = [b"\x70\x2e\x02\x01\x01\xb0\x29\x30\x27", &pair[..]].concat();
        assert_eq!(short, wanted);
        // Lengths from 128 on have their own length before them.
        for (length, wanted) in [
            (127, &[127][..]),
            (128, &[0x81, 128]),
            (300, &[0x82, 1, 44]),
        ] {
            let made = der(4, &vec![0; length]);
            assert_eq!(made[1..], [wanted, &vec![0; length]].concat());
        }
    }

    #[test]
    fn kinds_of_files_have_identifiers() {
        let kind = |extensions: &[&str], identifier: &str| FileType {
            name: "Kind".into(),
            extensions: extensions.iter().map(|e| (*e).to_owned()).collect(),
            mime: "text/x-kind".into(),
            identifier: identifier.into(),
            ..FileType::default()
        };
        let app = |file_types| App {
            file_types,
            ..App::new("A", "org.example.a", "1")
        };
        let text = |list: &Vec<Plist>| {
            let all = list.iter().map(|p| String::from_utf8(p.file()).unwrap());
            all.collect::<String>()
        };
        let [documents, imported] = documents(&app(vec![kind(&["TXT", "json"], "")]));
        let documents = text(&documents);
        assert!(documents.contains("<string>public.plain-text</string>"));
        assert!(documents.contains("<string>public.json</string>"));
        assert!(!documents.contains("CFBundleTypeExtensions"));
        assert!(imported.is_empty());

        let kinds = vec![
            kind(&["one", "two", "txt"], ""),
            kind(&["one"], ""),
            kind(&["drawing"], "com.example.drawing"),
        ];
        let [documents, imported] = super::documents(&app(kinds));
        assert_eq!(imported.len(), 3);
        let (documents, imported) = (text(&documents), text(&imported));
        for id in [
            "org.example.a.one",
            "org.example.a.two",
            "com.example.drawing",
        ] {
            assert!(documents.contains(id) && imported.contains(id), "{id}");
        }
        assert!(imported.contains("text/x-kind") && !imported.contains("<string>txt<"));

        let own = FileType {
            is_own: true,
            ..kind(&["mine"], "")
        };
        let [documents, imported] = super::documents(&app(vec![own]));
        assert!(text(&documents).contains("org.example.a.mine") && imported.is_empty());
    }
}
