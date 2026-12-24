//! A project for Xcode around a finished program. Only Xcode can sign for iPhones and give apps to the store, so it makes the `.ipa`.

use super::{common_info, oldest, sign};
use crate::icon::Icon;
use crate::tree::{Tree, clear};
use crate::xml::{Dict, Plist};
use crate::{App, Error, Package, Program, System};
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
    tree.file("Files/PrivacyInfo.xcprivacy", privacy());
    // An app that collects something, or uses more functions that need a reason, brings its own file with this name.
    for (name, data) in app.read_files()? {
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
    clear(&path, "Info.plist")?;
    tree.write(&path)?;
    let parts = tree.parts();
    let size = parts.iter().map(|p| p.size).sum();
    Ok(vec![Package { path, size, parts }])
}

fn info(app: &App) -> Dict {
    let up = "UIInterfaceOrientationPortrait";
    let left = "UIInterfaceOrientationLandscapeLeft";
    let right = "UIInterfaceOrientationLandscapeRight";
    let down = "UIInterfaceOrientationPortraitUpsideDown";
    let scenes = Dict::new().with("UIApplicationSupportsMultipleScenes", false);
    let mut info = common_info(app)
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
    if !app.file_types.is_empty() {
        info.set("LSSupportsOpeningDocumentsInPlace", true);
    }
    info
}

/// Why the program uses some functions of the system, which Apple's store wants to know. Of those on Apple's list, what Mosaic puts into a
/// program only calls `stat` and its relatives: https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api
///
/// What the app collects isn't known here, so nothing is said about it.
fn privacy() -> Vec<u8> {
    let files = Dict::new()
        .with(
            "NSPrivacyAccessedAPIType",
            "NSPrivacyAccessedAPICategoryFileTimestamp",
        )
        // For files in the space of the app, and for files that the user has chosen.
        .with("NSPrivacyAccessedAPITypeReasons", vec!["C617.1", "3B52.1"]);
    let all = Dict::new().with("NSPrivacyAccessedAPITypes", vec![Plist::from(files)]);
    Plist::from(all).file()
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
	/* The program in this project is finished: `mosaic build` makes the whole folder again. To make an .ipa:

	   xcodebuild archive -project {name}.xcodeproj -scheme {name} -destination generic/platform=iOS \
	     -archivePath App.xcarchive -allowProvisioningUpdates DEVELOPMENT_TEAM="$TEAM"
	   xcodebuild -exportArchive -archivePath App.xcarchive -exportOptionsPlist ExportOptions.plist -exportPath . \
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
