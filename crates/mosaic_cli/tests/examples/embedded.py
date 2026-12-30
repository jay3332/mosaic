#!/usr/bin/env python3
"""Builds the programs of the guides `into-*.md` as they stand there, and uses them: the values go in, a press on the fourth star comes out.

    python3 crates/mosaic_cli/tests/examples/embedded.py react|qt|macos|ios|android [folder for pictures and logs]

The blocks of a guide that have the name of a file are taken from it. What a program around them needs besides is in `embedded/`.
`react` needs npm and the Playwright beside this file, `qt` the headers of Qt 6 and CMake, `macos` and `ios` a Mac with Xcode, and `android` the SDK, a JDK,
Gradle, and an emulator that adb sees.
"""

import json
import os
import plistlib
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
MOSAIC = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve() / "debug/mosaic"
BLOCK = re.compile(r"^```\S+ (\S+)\n(.*?)^```$", re.M | re.S)


def run(*command, **more):
    command = [str(part) for part in command]
    done = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **{"timeout": 1500, **more})
    text = done.stdout.decode(errors="replace")
    if done.returncode:
        sys.exit(f"{' '.join(command)} ended with {done.returncode}\n{text[-6000:]}")
    return text


def program(guide, system, out):
    """A folder with the package in `mosaic`, the files of the guide for this system, and those of the program around them."""
    folder = out / f"{system}-shop"
    shutil.rmtree(folder, ignore_errors=True)
    shutil.copytree(HERE / "embedded" / guide, folder)
    page = "swiftui" if guide in ("swift", "uikit") else guide
    for name, text in BLOCK.findall((ROOT / f"docs/guide/into-{page}.md").read_text(encoding="utf-8")):
        path = {"react/": "", "qt/": "", "swift/": "", "uikit/": "", "android/": "app/src/main/java/com/example/shop/"}
        prefix = next((prefix for prefix in path if name.startswith(prefix)), None)
        file = folder / (path[prefix] + name.removeprefix(prefix) if prefix else f"mosaic/{name}")
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text, encoding="utf-8")
    return folder


def react(out):
    folder = program("react", "react", out)
    print(run(MOSAIC, "build", "mosaic", "--target", "web", "--out", "public/mosaic/review", cwd=folder), end="")
    run("npm", "install", "--no-audit", "--no-fund", cwd=folder)
    print(run("node", folder / "look.mjs", HERE, out / "react.png", cwd=folder, timeout=300), end="")


def qt(out):
    folder = program("qt", "qt", out)
    print(run(MOSAIC, "build", "mosaic", "--lib", cwd=folder), end="")
    run("cmake", "-B", "build", "-DCMAKE_BUILD_TYPE=Release", "-DCMAKE_CXX_FLAGS=-Wall -Wextra -Werror", cwd=folder)
    run("cmake", "--build", "build", cwd=folder)
    environment = {**os.environ, "QT_QPA_PLATFORM": "offscreen"}
    print(run(folder / "build/shop", out / "qt.png", cwd=folder, env=environment, timeout=60), end="")


def swift(system, out):
    folder = program("swift", system, out)
    print(run(MOSAIC, "build", "mosaic", "--target", "web", "--out", "review", cwd=folder), end="")
    app = folder / "Shop.app"
    is_mac = system == "macos"
    inside, files = (app / "Contents/MacOS", app / "Contents/Resources") if is_mac else (app, app)
    for path in (inside, files):
        path.mkdir(parents=True, exist_ok=True)
    shutil.copytree(folder / "review", files / "review")
    shutil.copy(folder / "Info.plist", app / "Contents" if is_mac else app)
    sdk, target = ("macosx", "arm64-apple-macos12.0") if is_mac else ("iphonesimulator", "arm64-apple-ios15.0-simulator")
    sources = [folder / name for name in ("MosaicPage.swift", "Review.swift", "Shop.swift")]
    said = run("xcrun", "-sdk", sdk, "swiftc", "-parse-as-library", "-target", target, *sources, "-o", inside / "Shop")
    print(said, end="")
    if is_mac:
        look(system, run(inside / "Shop", timeout=120))
    else:
        simulated(app, system)
        uikit(out)


def uikit(out):
    """The same component without a page, in the view that is beside the library."""
    folder = program("uikit", "uikit", out)
    run("rustup", "target", "add", "aarch64-apple-ios", "aarch64-apple-ios-sim")
    print(run(MOSAIC, "build", "mosaic", "--lib", "--target", "ios", "--out", "books", cwd=folder), end="")
    framework = folder / "books/books.xcframework"
    app = folder / "Shop.app"
    app.mkdir()
    shutil.copy(folder / "Info.plist", app)
    sources = [folder / "books/MosaicView.swift", folder / "ReviewView.swift", folder / "Shop.swift"]
    for sdk, target, place in (
        ("iphoneos", "arm64-apple-ios15.0", "ios-arm64"),
        ("iphonesimulator", "arm64-apple-ios15.0-simulator", "ios-arm64-simulator"),
    ):
        where = framework / place
        command = ["xcrun", "-sdk", sdk, "swiftc", "-parse-as-library", "-target", target, "-F", where, "-framework", "books"]
        run("plutil", "-lint", where / "books.framework/Info.plist", where / "books.framework/PrivacyInfo.xcprivacy")
        print(run(*command, *sources, "-o", app / "Shop"), end="")
    simulated(app, "uikit", out / "uikit.png")
    xcode(folder)


def xcode(folder):
    """The same app with Xcode: with a library from before, with the new one in its place, and with that embedded, as Xcode does it for a framework."""
    framework = folder / "books/books.xcframework"
    new = folder / "new.xcframework"
    shutil.move(framework, new)
    libraries = []
    for place in sorted(path.name for path in new.iterdir() if path.is_dir()):
        inside, to = new / place / "books.framework", framework / place
        headers = to / "Headers/books"
        headers.mkdir(parents=True)
        shutil.copy(inside / "books", to / "libbooks.a")
        shutil.copy(inside / "Headers/books.h", headers)
        (headers / "module.modulemap").write_text((inside / "Modules/module.modulemap").read_text().removeprefix("framework "))
        libraries.append(place)
    info = plistlib.loads((new / "Info.plist").read_bytes())
    for one in info["AvailableLibraries"]:
        one.update(HeadersPath="Headers", LibraryPath="libbooks.a")
    (framework / "Info.plist").write_bytes(plistlib.dumps(info))

    def build(sdk, embeds):
        (folder / "Shop.xcodeproj").mkdir(exist_ok=True)
        (folder / "Shop.xcodeproj/project.pbxproj").write_text(project(embeds))
        places = [f"SYMROOT={folder}/built", f"OBJROOT={folder}/between"]
        run("xcodebuild", "-project", "Shop.xcodeproj", "-target", "Shop", "-configuration", "Debug", "-sdk", sdk, "ARCHS=arm64", *places, "build", cwd=folder)
        app = folder / f"built/Debug-{sdk}/Shop.app"
        found = [str(path.relative_to(app)) for path in app.rglob("*.xcprivacy")]
        print(f"Xcode, {sdk}, {'embedded' if embeds else 'only linked'}: {found}")
        if found != (["Frameworks/books.framework/PrivacyInfo.xcprivacy"] if embeds else []):
            sys.exit(f"these privacy files are in the app: {found}")
        return app

    build("iphonesimulator", False)
    print(f"that was a library as it was before, in {libraries}")
    shutil.rmtree(framework)
    shutil.move(new, framework)
    # Whoever has a project from before changes nothing in it.
    simulated(build("iphonesimulator", False), "uikit, only linked")
    simulated(build("iphonesimulator", True), "uikit, embedded")
    build("iphoneos", True)


def project(embeds):
    """A project for Xcode with the three files in Swift and the framework."""
    objects = {}

    def add(isa, **more):
        objects[f"{len(objects) + 1:024X}"] = {"isa": isa, **more}
        return f"{len(objects):024X}"

    def settings(**more):
        one = add("XCBuildConfiguration", name="Debug", buildSettings=more)
        return add("XCConfigurationList", buildConfigurations=[one], defaultConfigurationName="Debug")

    def phase(isa, *files, **more):
        return add(isa, buildActionMask="2147483647", files=[*files], runOnlyForDeploymentPostprocessing="0", **more)

    names = ("books/MosaicView.swift", "ReviewView.swift", "Shop.swift")
    sources = [add("PBXFileReference", lastKnownFileType="sourcecode.swift", path=name, sourceTree="<group>") for name in names]
    library = add("PBXFileReference", lastKnownFileType="wrapper.xcframework", path="books/books.xcframework", sourceTree="<group>")
    app = add("PBXFileReference", explicitFileType="wrapper.application", path="Shop.app", sourceTree="BUILT_PRODUCTS_DIR")
    phases = [
        phase("PBXSourcesBuildPhase", *(add("PBXBuildFile", fileRef=source) for source in sources)),
        phase("PBXFrameworksBuildPhase", add("PBXBuildFile", fileRef=library)),
    ]
    if embeds:
        copied = add("PBXBuildFile", fileRef=library, settings={"ATTRIBUTES": ["CodeSignOnCopy", "RemoveHeadersOnCopy"]})
        phases.append(phase("PBXCopyFilesBuildPhase", copied, name="Embed Frameworks", dstPath="", dstSubfolderSpec="10"))
    target = add(
        "PBXNativeTarget",
        name="Shop",
        productName="Shop",
        productReference=app,
        productType="com.apple.product-type.application",
        buildPhases=phases,
        buildRules=[],
        dependencies=[],
        buildConfigurationList=settings(
            CODE_SIGNING_ALLOWED="NO",
            INFOPLIST_FILE="Info.plist",
            IPHONEOS_DEPLOYMENT_TARGET="15.0",
            PRODUCT_BUNDLE_IDENTIFIER="com.example.shop",
            PRODUCT_NAME="Shop",
            SDKROOT="iphoneos",
            SWIFT_VERSION="5.0",
        ),
    )
    root = add(
        "PBXProject",
        buildConfigurationList=settings(),
        compatibilityVersion="Xcode 14.0",
        mainGroup=add("PBXGroup", children=[*sources, library, app], sourceTree="<group>"),
        targets=[target],
    )

    def written(value):
        if isinstance(value, dict):
            return "{" + "".join(f"{json.dumps(key)} = {written(one)};\n" for key, one in value.items()) + "}"
        return f"({', '.join(map(written, value))})" if isinstance(value, list) else json.dumps(value)

    whole = {"archiveVersion": "1", "classes": {}, "objectVersion": "56", "objects": objects, "rootObject": root}
    return f"// !$*UTF8*$!\n{written(whole)}\n"


def simulated(app, name, picture=None):
    """Runs an app in the simulator of a phone."""
    devices = json.loads(run("xcrun", "simctl", "list", "devices", "available", "-j"))["devices"]
    phones = [phone["udid"] for system, all in sorted(devices.items(), reverse=True) if "iOS" in system for phone in all if "iPhone" in phone["name"]]
    run("xcrun", "simctl", "bootstatus", phones[0], "-b")
    run("xcrun", "simctl", "install", phones[0], app)
    # It ends by itself, but its code isn't told.
    said = run("xcrun", "simctl", "launch", "--console-pty", phones[0], "com.example.shop", timeout=180)
    if picture:
        # The app has written it, because nothing is on the screen any more.
        data = run("xcrun", "simctl", "get_app_container", phones[0], "com.example.shop", "data").strip()
        shutil.copy(Path(data) / "Documents/shop.png", picture)
    look(name, said)


def look(name, said):
    print(said, end="")
    if "wrong" in said or "done" not in said:
        sys.exit(f"the program for {name} doesn't do what it should")


def android(out):
    folder = program("android", "android", out)
    run("rustup", "target", "add", "aarch64-linux-android", "x86_64-linux-android")
    adb = Path(os.environ["ANDROID_HOME"]) / "platform-tools/adb"
    # A version that the plugin for Android knows, whichever is installed.
    start = out / "gradle-start"
    start.mkdir(exist_ok=True)
    (start / "settings.gradle").write_text("")
    run("gradle", "wrapper", "--gradle-version", "8.9", cwd=start)
    # It doesn't run with the newest Java, and GitHub names the others so.
    java = next((os.environ[name] for name in ("JAVA_HOME_17_X64", "JAVA_HOME_21_X64") if name in os.environ), os.environ.get("JAVA_HOME", ""))
    environment = {**os.environ, "PATH": f"{MOSAIC.parent}{os.pathsep}{os.environ['PATH']}", "JAVA_HOME": java}
    print(run(start / "gradlew", "-p", folder, "--console=plain", ":app:assembleRelease", env=environment)[-1500:], end="")
    package = next(folder.glob("app/build/outputs/apk/release/*.apk"))
    run(adb, "install", "-r", package)
    run(adb, "logcat", "-c")

    def seen(wanted):
        """What is on the screen, as soon as all of this is there."""
        text = ""
        for _ in range(30):
            dump = subprocess.run([adb, "exec-out", "uiautomator", "dump", "/dev/tty"], capture_output=True, timeout=60)
            text = dump.stdout.decode(errors="replace")
            if all(part in text for part in wanted):
                return text
            # The launcher of the emulator can be slow after the start, and its dialog is in front of everything.
            button = re.search(r'resource-id="android:id/aerr_close"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', text)
            if button and "Launcher isn't responding" in text:
                left, top, right, bottom = map(int, button.groups())
                run(adb, "shell", "input", "tap", (left + right) // 2, (top + bottom) // 2)
            time.sleep(2)
        (out / "android.log").write_text(run(adb, "logcat", "-d"))
        sys.exit(f"the screen doesn't have {wanted}:\n{text[:6000]}")

    for activity in ("ComposeActivity", "ViewsActivity"):
        run(adb, "shell", "am", "start", "-W", "-n", f"com.example.shop/.{activity}")
        screen = seen(["Emma", "2 stars", "RadioButton"])
        stars = [re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', node) for node in re.findall(r"<node[^>]*RadioButton[^>]*>", screen)]
        if len(stars) != 5:
            sys.exit(f"{len(stars)} stars in {activity}:\n{screen[:6000]}")
        left, top, right, bottom = map(int, stars[3].groups())
        run(adb, "shell", "input", "tap", (left + right) // 2, (top + bottom) // 2)
        seen(["Emma", "4 stars"])
        (out / f"android-{activity}.png").write_bytes(subprocess.run([adb, "exec-out", "screencap", "-p"], capture_output=True).stdout)
        print(f"{activity}: the values went in, and the fourth star came out")
    (out / "android.log").write_text(run(adb, "logcat", "-d"))


def main():
    system = sys.argv[1]
    out = Path(sys.argv[2] if len(sys.argv) > 2 else ROOT / "target/embedded").resolve()
    out.mkdir(parents=True, exist_ok=True)
    {"react": react, "qt": qt, "android": android}.get(system, lambda out: swift(system, out))(out)
    print(f"fine: {system}")


main()
