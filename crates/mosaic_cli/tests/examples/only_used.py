#!/usr/bin/env python3
"""Builds a program with only a text, and one for each service, and looks for the names of the services in the packages.

    cargo build -p mosaic_cli && python3 crates/mosaic_cli/tests/examples/only_used.py linux|windows|macos|ios|android [folder] [--look]

Stores read such names, and ask what they are for. So the program with a text may have none of them, and each other one has its own. With `--look` nothing is an error, and everything that is found is written down, with the sizes.
"""

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]

# What a program does after a press, with the service that it needs. The first word is the module, if it needs one.
SERVICES = {
    "camera": None,
    "clipboard": ("", "clipboard", "let _ = await clipboard.write_text(\"a\")"),
    "clipboard_pictures": ("", "clipboard", "let _ = await clipboard.write_picture(\"a\".to_bytes())"),
    "files": ("", "files", "let _ = await files.choose()"),
    "gamepad": ("gamepad", "gamepad", "gamepad.rumble()"),
    "haptics": ("haptics", "haptics", "haptics.tap(.impact)"),
    "http": ("", "http", "let _ = await http.get(\"https://example.com\")"),
    "location": ("location", "location", "let _ = await location.now()"),
    "microphone": ("media", "microphone", "let _ = await microphone.record(at_most: 1s)"),
    "notifications": ("", "notifications", "let _ = await notifications.show(\"a\")"),
    "notifications_later": ("", "notifications, clock", "let _ = await notifications.schedule(\"a\", at: clock.now(), id: \"a\")"),
    "secrets": ("secrets", "secrets", "let _ = await secrets.set(\"a\", \"b\")"),
    "share": ("", "share", "let _ = await share.send(\"a\")"),
    "sound": ("media", "player", "player.play(Media.url(\"https://example.com/a.mp3\"))"),
    "speech": ("speech", "speech", "let _ = await speech.say(\"a\")"),
    "storage": ("", "storage", "storage.set(\"a\", \"b\")"),
}

PLAIN = """app Plain {
  id = "org.example.plain"
  window Main(title: "Plain") { Text("Hello") }
}
"""

CAMERA = """import std.media.{CameraView}

app Plain {
  id = "org.example.plain"
  camera_reason = "To show it."
  window Main(title: "Plain") { CameraView(label: "What it sees") }
}
"""

PROGRAM = """import std.ui.{Button}
IMPORT
component Home {
  consume SERVICE
  Button("Do it", on click => { STATEMENT })
}

app Plain {
  id = "org.example.plain"
  REASON
  window Main(title: "Plain") { Home() }
}
"""

# Texts that are in a package because of a service: of what the system has for it, and of what Mosaic has for it. Not `libcurl` on Linux, which is only
# opened when it is needed, and which a picture may need, whose address nobody knows before.
# Nor what a finger feels, which it does by itself where something comes loose.
NAMES = {
    "linux": {
        "gamepad": ["/dev/input"],
        # Not `org.freedesktop.GeoClue2.Manager`: linkers keep constants of 32 bytes together, also those that nobody uses.
        "location": ["GeoClue2.Client", "portal.Location"],
        "notifications": ["org.freedesktop.Notifications"],
        "secrets": ["org.freedesktop.secrets", "Secret.Collection"],
        "speech": ["speechd", "speech-dispatcher"],
    },
    "windows": {
        "gamepad": ["Windows.Gaming.Input"],
        "http": ["WinHttpOpen", "WinHttpWebSocket"],
        "location": ["Windows.Devices.Geolocation"],
        "notifications": ["Windows.UI.Notifications"],
    },
    "macos": {
        "camera": ["AVCaptureVideoDataOutput", "NSCameraUsageDescription"],
        "gamepad": ["GameController.framework", "GCController"],
        "http": ["NSURLSession"],
        "location": ["CoreLocation.framework", "CLLocationManager", "NSLocationUsageDescription"],
        "microphone": ["AudioQueueNewInput", "NSMicrophoneUsageDescription"],
        "notifications": ["UserNotifications.framework", "UNUserNotificationCenter"],
        "secrets": ["Security.framework", "SecItemAdd"],
        "share": ["NSSharingServicePicker"],
        "sound": ["mach_absolute_time"],
        "speech": ["AVFoundation.framework", "AVSpeechSynthesizer"],
    },
    "ios": {
        "camera": ["AVCaptureVideoDataOutput", "NSCameraUsageDescription"],
        "gamepad": ["GameController.framework", "GCController"],
        "http": ["NSURLSession"],
        "location": ["CoreLocation.framework", "CLLocationManager", "NSLocationWhenInUseUsageDescription"],
        "microphone": ["AudioQueueNewInput", "NSMicrophoneUsageDescription"],
        "notifications": ["UserNotifications.framework", "UNUserNotificationCenter"],
        "secrets": ["Security.framework", "SecItemAdd"],
        "share": ["UIActivityViewController"],
        "sound": ["mach_absolute_time", "NSPrivacyAccessedAPICategorySystemBootTime"],
        "speech": ["AVFoundation.framework", "AVSpeechSynthesizer"],
    },
    "android": {
        "camera": ["Ldev/mosaic/Devices;", "permission.CAMERA"],
        "gamepad": ["Ldev/mosaic/Gamepads;", "Landroid/hardware/input/InputManager;"],
        "http": ["Ldev/mosaic/Web;", "Ljava/net/HttpURLConnection;", "android.permission.INTERNET"],
        "location": ["Ldev/mosaic/Position;", "Landroid/location/LocationManager;", "ACCESS_FINE_LOCATION"],
        "notifications": ["Ldev/mosaic/Notes;", "Ldev/mosaic/Messages;", "Landroid/app/NotificationManager;", "POST_NOTIFICATIONS"],
        "microphone": ["Ldev/mosaic/Devices;", "RECORD_AUDIO"],
        "secrets": ["AndroidKeyStore"],
        "sound": ["Ldev/mosaic/Media;", "Landroid/media/AudioManager;", "Landroid/media/session/MediaSession;"],
        "speech": ["Ldev/mosaic/Voice;", "Landroid/speech/tts/TextToSpeech;"],
    },
}


def program(name):
    if name == "text":
        return PLAIN
    if name == "camera":
        return CAMERA
    module, service, statement = SERVICES[name]
    names = f"Media, {service}" if name == "sound" else service
    return (
        PROGRAM.replace("IMPORT\n", f"import std.{module}.{{{names}}}\n\n" if module else "\n")
        .replace("SERVICE", service)
        .replace("STATEMENT", statement)
        .replace("  REASON\n", f"  {name}_reason = \"To show it.\"\n" if name in ("location", "microphone") else "")
    )


def contents(folder):
    """Everything in the packages, also what is packed in them, but for the texts of licenses. A disk image has the same as the app beside it."""
    for path in sorted(folder.rglob("*")):
        if not path.is_file() or "icenses" in path.name or path.suffix in (".dmg", ".aab", ".AppImage", ".deb"):
            continue
        if path.suffix in (".apk", ".zip"):
            with zipfile.ZipFile(path) as packed:
                for one in packed.namelist():
                    yield one, packed.read(one)
        else:
            yield str(path.relative_to(folder)), path.read_bytes()


def has(data, text):
    return text.encode() in data or text.encode("utf-16-le") in data


def facts(system, name, data):
    """What else somebody may want to know about a file."""
    texts = {text.decode() for text in re.findall(rb"[\x20-\x7e]{6,}", data)}
    if data[:4] in (b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe"):
        yield "frameworks", re.findall(rb"/(\w+)\.framework/", data)
        with tempfile.NamedTemporaryFile() as file:
            file.write(data)
            file.flush()
            names = subprocess.run(["nm", "-u", file.name], capture_output=True).stdout.decode().split()
        # Those on Apple's list for which an app has to give a reason.
        listed = r"_(f|l)?stat(fs|vfs)?(at)?(64)?|_f?getattrlist\w*|_mach_absolute_time|.*NSUserDefaults|.*NSFile\w*Date.*|.*NSFileSystem\w*Size"
        yield "imports with a reason", [one for one in names if re.fullmatch(listed, one)]
        yield "imports", [f"{len(names)}"]
    elif name.endswith(".dex"):
        yield "classes", re.findall(rb"Ldev/mosaic/[\w$]+;", data)
        yield "of Android", re.findall(rb"Landroid/[\w/$]+;", data)
    elif name.endswith(("Info.plist", ".xcprivacy")):
        yield "keys", re.findall(rb"<key>(\w+)</key>", data)
    elif name == "AndroidManifest.xml":
        wide = re.findall(rb"(?:[\x20-\x7e]\0){4,}", data)
        yield "manifest", [text.decode("utf-16-le") for text in wide] or sorted(texts)
    elif system == "windows" and name.endswith(".exe"):
        yield "libraries", [text for text in texts if text.lower().endswith(".dll")]
    elif system == "linux" and data[:4] == b"\x7fELF":
        yield "libraries", [text for text in texts if re.fullmatch(r"lib[\w+-]+\.so(\.\d+)*", text)]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("system", choices=NAMES)
    parser.add_argument("folder", nargs="?", type=Path, default=ROOT / "target/only-used")
    parser.add_argument("--look", action="store_true")
    parser.add_argument("--only", nargs="*", help="names of services, and `text`")
    parser.add_argument("--write", action="store_true", help="only write the programs")
    options = parser.parse_args()
    system, all_names = options.system, NAMES[options.system]
    folder = options.folder.resolve() / system
    mosaic = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug" / ("mosaic.exe" if os.name == "nt" else "mosaic")
    wrong = []
    for name in options.only or ["text", *SERVICES]:
        place = folder / name
        shutil.rmtree(place, ignore_errors=True)
        place.mkdir(parents=True)
        source = place / "plain.mos"
        source.write_text(program(name))
        if options.write:
            continue
        begun = time.monotonic()
        out = place / "out"
        done = subprocess.run([mosaic, "build", source, "--target", system, "--out", out, "--color", "never"], capture_output=True)
        if done.returncode:
            said = (done.stdout + done.stderr).decode(errors="replace")
            wrong.append(f"{name} isn't built:\n{said[-3000:]}")
            print(wrong[-1], flush=True)
            continue
        files = list(contents(out))
        found = {service: [text for text in texts if any(has(data, text) for _, data in files)] for service, texts in all_names.items()}
        found = {service: texts for service, texts in found.items() if texts}
        print(f"\n== {name} on {system}, {time.monotonic() - begun:.0f} s: {found or 'nothing'}")
        for path in sorted(out.rglob("*")):
            if path.is_file() and path.stat().st_size > 20_000:
                print(f"  {path.stat().st_size:>10,}  {path.relative_to(out)}")
        for one, data in files:
            if one.endswith(".dex"):
                print(f"  {len(data):>10,}  {one}")
        if options.look:
            for one, data in files:
                if len(data) > 100_000 or one.endswith((".dex", ".plist", ".xcprivacy", ".xml")):
                    print(f"  {one}: {len(data):,}")
                    for about, texts in facts(system, one, data):
                        texts = sorted({text if isinstance(text, str) else text.decode() for text in texts})
                        print(f"    {about}: {', '.join(texts)}")
        sys.stdout.flush()
        own = name.split("_")[0]
        if name == "text" and found:
            wrong.append(f"a program with a text has {found}")
        elif own in all_names and own not in found:
            wrong.append(f"the program for {name} has none of {all_names[own]}")
    if wrong and not options.look:
        sys.exit("\n".join(wrong))


main()
