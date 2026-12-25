//! What other programs see and can do over D-Bus. Without `dbus-run-session` and `dbus-send`, nothing is tested.
#![cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]

#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::process::{Command, id};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use mosaic_media::{Controls, Program, Shown, Wish};

/// Says that this process has a bus of its own.
const MARK: &str = "MOSAIC_TEST_BUS";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

/// Asks for something, as another program would. An error of the bus is the answer too.
fn ask(member: &str, arguments: &[&str]) -> String {
    let mut command = Command::new("dbus-send");
    command
        .args(["--session", "--print-reply", "--reply-timeout=5000"])
        .arg(format!(
            "--dest=org.mpris.MediaPlayer2.needle.instance{}",
            id()
        ))
        .args(["/org/mpris/MediaPlayer2", member])
        .args(arguments);
    let output = command.output().expect("dbus-send is there");
    let text = [output.stdout, output.stderr].concat();
    String::from_utf8_lossy(&text).into_owned()
}

fn property(name: &str) -> String {
    let arguments = [&format!("string:{PLAYER}"), &format!("string:{name}")];
    ask(
        "org.freedesktop.DBus.Properties.Get",
        &arguments.map(String::as_str),
    )
}

/// Waits until a property is this, because the news go through another thread.
fn wait(name: &str, value: &str) {
    let start = Instant::now();
    loop {
        let text = property(name);
        if text.contains(value) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "{text}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wish(wishes: &Receiver<Wish>) -> Option<Wish> {
    wishes.recv_timeout(Duration::from_secs(5)).ok()
}

#[test]
fn others_see_what_plays_and_ask() {
    if std::env::var_os(MARK).is_none() {
        let is_there = |name| Command::new(name).arg("--version").output().is_ok();
        if !is_there("dbus-run-session") || !is_there("dbus-send") {
            return left_out("there is no D-Bus");
        }
        let folder = std::env::temp_dir().join(format!("mosaic-media-{}", id()));
        std::fs::create_dir_all(&folder).unwrap();
        let output = Command::new("dbus-run-session")
            .arg("--")
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "others_see_what_plays_and_ask", "--nocapture"])
            .env(MARK, "1")
            .env("XDG_RUNTIME_DIR", &folder)
            .output()
            .unwrap();
        // The pictures are gone with the player.
        let left: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name.to_string_lossy().contains("cover"))
            .collect();
        std::fs::remove_dir_all(&folder).unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{text}");
        assert!(left.is_empty(), "{left:?}");
        return;
    }

    let (sender, wishes) = channel();
    let program = Program {
        name: "Needle",
        id: "com.example.needle",
        window: None,
    };
    let mut controls = Controls::new(program, move |wish| {
        let _ = sender.send(wish);
    });
    let mut shown = Shown {
        title: "Größe \"3\"".to_owned(),
        by: "Ann & Bo".to_owned(),
        cover: Some(b"\x89PNG and more"[..].into()),
        length: Some(Duration::from_secs(200)),
        position: Duration::from_secs(100),
        is_running: false,
        has_next: true,
        ..Shown::default()
    };
    controls.show(Some(&shown));
    wait("PlaybackStatus", "\"Paused\"");
    let all = property("Metadata");
    for part in [
        "string \"Größe \"3\"\"",
        "string \"Ann & Bo\"",
        "int64 200000000",
        "string \"file:///",
    ] {
        assert!(all.contains(part), "{part} in {all}");
    }
    assert!(!all.contains("xesam:album"));
    let address = all.split("file://").nth(1).unwrap();
    let file = address.split('"').next().unwrap();
    assert_eq!(std::fs::read(file).unwrap(), b"\x89PNG and more");
    assert!(property("Position").contains("int64 100000000"));
    assert!(property("CanGoNext").contains("true"));
    assert!(property("CanGoPrevious").contains("false"));
    assert!(property("Nothing").contains("InvalidArgs"));

    for (member, arguments, expected) in [
        ("Player.PlayPause", vec![], Wish::Toggle),
        ("Player.Play", vec![], Wish::Resume),
        ("Player.Pause", vec![], Wish::Pause),
        ("Player.Next", vec![], Wish::Next),
        ("Player.Previous", vec![], Wish::Previous),
        ("Player.Stop", vec![], Wish::Stop),
        ("Player.Seek", vec!["int64:-2500000"], Wish::Skip(-2.5)),
        ("Raise", vec![], Wish::Raise),
    ] {
        ask(&format!("org.mpris.MediaPlayer2.{member}"), &arguments);
        assert_eq!(wish(&wishes), Some(expected), "{member}");
    }
    // Only for the recording that plays now.
    let set = format!("{PLAYER}.SetPosition");
    let track = |number| format!("objpath:/org/mpris/MediaPlayer2/track/{number}");
    ask(&set, &[&track(0), "int64:7000000"]);
    ask(&set, &[&track(1), "int64:-1"]);
    ask(&set, &[&track(1), "int64:9000000"]);
    assert_eq!(wish(&wishes), Some(Wish::Seek(Duration::from_secs(9))));
    // What makes no sense is refused and doesn't end the connection.
    assert!(ask(&format!("{PLAYER}.Fly"), &[]).contains("UnknownMethod"));
    assert!(ask(&format!("{PLAYER}.Seek"), &["string:far"]).contains("UnknownMethod"));

    shown.is_running = true;
    shown.has_next = false;
    controls.show(Some(&shown));
    wait("PlaybackStatus", "\"Playing\"");
    wait("CanGoNext", "false");
    // Time goes on by itself.
    let start = Instant::now();
    while property("Position").contains("int64 1000") {
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    controls.show(None);
    let start = Instant::now();
    while !property("PlaybackStatus").contains("ServiceUnknown") {
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    // And once more.
    controls.show(Some(&shown));
    wait("PlaybackStatus", "\"Playing\"");
    assert_eq!(wishes.try_recv().ok(), None);
}
