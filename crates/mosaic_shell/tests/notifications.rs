//! Notifications on Linux: with services that the tests play, and with dunst, mako and GNOME's shell.
#![cfg(all(target_os = "linux", feature = "x11", feature = "wayland"))]

mod support;

use std::path::PathBuf;
use std::time::Duration;

use support::bus::python;
use support::*;

/// Long enough for what doesn't happen.
const SOON: Duration = Duration::from_millis(400);

fn script() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/support/notes.py"]
        .iter()
        .collect()
}

fn play(x: &x11::Desktop, python: &str, who: &[&str]) -> Probe {
    let mut command = x.command(python);
    command.arg(script()).args(who);
    let mut service = Probe::run(command);
    service.wait_for(&["ready"]);
    service
}

/// A desktop with this service. The bus comes last, because the others end with it.
fn with_service(name: &str, who: &[&str]) -> Option<(x11::Desktop, String, Probe, Running)> {
    let mut x = x11::Desktop::start(name, false)?;
    let python = python(&script()).filter(|_| installed(&["dbus-daemon"]))?;
    let bus = x.start_bus();
    let service = play(&x, &python, who);
    Some((x, python, service, bus))
}

const TOLD: (&str, &str) = ("PROBE_TOLD", "1");

#[test]
fn each_notification_has_its_number() {
    let _alone = alone();
    let Some((x, python, mut service, _bus)) = with_service("notes", &["body-markup", "actions"])
    else {
        return;
    };
    let mut probe = x.probe(&[TOLD]);
    // Nobody is asked before the first one.
    assert_eq!(service.wait(&["("], SOON), None);
    probe.tell("notify Hello <1>|Tom & <b>Jerry</b>|Yes|No");
    probe.wait_for(&["notify RequestId(1)"]);
    service.wait_for(&["GetCapabilities"]);
    let line = service.wait_for(&["Notify"]);
    assert_eq!(
        line,
        "Notify ('Probe', 0, 'org.mosaic.Probe', 'Hello <1>', 'Tom &amp; &lt;b&gt;Jerry&lt;/b&gt;', \
         ['default', '', '0', 'Yes', '1', 'No'], {'desktop-entry': 'org.mosaic.Probe'}, -1)"
    );
    probe.wait_for(&["notice Notification(RequestId(1), Shown)"]);
    // Another program can't click it.
    service.tell("stranger click 1 default");
    service.wait_for(&["tried"]);
    assert_eq!(probe.wait(&["notice"], SOON), None);
    probe.tell("notify Second|");
    // It isn't asked again.
    assert!(service.wait_for(&["("]).starts_with("Notify"));
    probe.wait_for(&["notice Notification(RequestId(2), Shown)"]);
    probe.tell("renotify 1 New|text");
    service.wait_for(&["Notify", ", 1, ", "'New', 'text'"]);
    probe.wait_for(&["notice Notification(RequestId(1), Shown)"]);
    service.tell("click 1 1");
    probe.wait_for(&["notice Notification(RequestId(1), Action(1))"]);
    // Some services leave it there.
    service.wait_for(&["CloseNotification (1,)"]);
    service.tell("close 1");
    service.tell("click 2 default");
    probe.wait_for(&["notice Notification(RequestId(2), Clicked)"]);
    // The first one comes back with its number, and goes when the user puts it away.
    probe.tell("renotify 1 Again|");
    service.wait_for(&["Notify", ", 0, ", "'Again'"]);
    probe.wait_for(&["notice Notification(RequestId(1), Shown)"]);
    service.tell("close 3");
    probe.wait_for(&["notice Notification(RequestId(1), Closed)"]);
    // Nothing is said about one that the program takes away.
    probe.tell("notify Third|");
    probe.wait_for(&["RequestId(3), Shown"]);
    probe.tell("withdraw 3");
    service.wait_for(&["CloseNotification (4,)"]);
    service.tell("close 4");
    assert_eq!(probe.wait(&["notice"], SOON), None);
    // Those of a service that ends are gone, and the next one is asked what it can do.
    probe.tell("notify Fourth|");
    probe.wait_for(&["RequestId(4), Shown"]);
    service.tell("end");
    probe.wait_for(&["notice Notification(RequestId(4), Closed)"]);
    probe.tell("notify Fifth|");
    probe.wait_for(&["notice Notification(RequestId(5), Refused)"]);
    let mut service = play(&x, &python, &[]);
    probe.tell("notify Sixth|<b> & </b>|Button");
    service.wait_for(&["GetCapabilities"]);
    // This one has neither buttons nor signs with a meaning.
    service.wait_for(&["Notify", "'Sixth', '<b> & </b>', [], "]);
    probe.wait_for(&["notice Notification(RequestId(6), Shown)"]);
}

#[test]
fn changes_wait_for_the_answer_of_a_slow_service() {
    let _alone = alone();
    let Some((x, _, mut service, _bus)) = with_service("slow-notes", &["actions"]) else {
        return;
    };
    let mut probe = x.probe(&[TOLD]);
    service.tell("slow 300");
    service.wait_for(&["slow"]);
    // Only the last content of each counts, and one that is taken away before it was sent never comes.
    for line in [
        "notify A|1",
        "renotify 1 A|2",
        "notify B|",
        "withdraw 2",
        "notify C|",
    ] {
        probe.tell(line);
    }
    service.wait_for(&["Notify", "'A', '2'"]);
    service.wait_for(&["Notify", "'C'"]);
    // While these are on their way.
    for line in ["renotify 1 A|3", "renotify 1 A|4", "withdraw 3"] {
        probe.tell(line);
    }
    probe.wait_for(&["RequestId(1), Shown"]);
    service.wait_for(&["Notify", ", 1, ", "'A', '4'"]);
    service.read = 0;
    service.wait_for(&["CloseNotification (2,)"]);
    probe.wait_for(&["RequestId(1), Shown"]);
    let all = [service.lines(), probe.lines()].concat().join("\n");
    assert!(!all.contains("'B'") && !all.contains("'3'"), "{all}");
    assert!(!all.contains("RequestId(3), S"), "{all}");
    // The last one goes out before the end.
    probe.tell("notify D|");
    probe.tell("q");
    service.wait_for(&["Notify", "'D'"]);
}

/// No desktop shows one at a time, so the program does it itself, if there is a service.
#[test]
fn nothing_is_planned_on_linux() {
    let _alone = alone();
    for who in [&[][..], &["portal"]] {
        let Some((x, _, mut service, bus)) = with_service("plan", who) else {
            return;
        };
        let sandbox = [TOLD, ("FLATPAK_ID", "org.mosaic.Probe")];
        let mut probe = x.probe(if who.is_empty() { &[TOLD] } else { &sandbox });
        for number in 1..3 {
            probe.tell("plan tea 100 Tea|It is ready");
            probe.wait_for(&[&format!("Notification(RequestId({number}), Unplanned)")]);
        }
        probe.tell("unplan tea");
        assert_eq!(service.wait(&["Notif"], SOON), None);
        drop(probe);
        // Without a bus. One that runs would be found in the folder of the session, also if nobody says its address.
        drop(bus);
        let mut x = x;
        x.bus = None;
        let mut probe = x.probe(&[TOLD]);
        probe.tell("plan tea 100 Tea|It is ready");
        probe.wait_for(&["Notification(RequestId(1), Refused)"]);
    }
}

#[test]
fn a_program_hears_that_nobody_shows_its_notification() {
    let _alone = alone();
    let Some((x, _, mut service, bus)) = with_service("refuse-notes", &["refuse"]) else {
        return;
    };
    let mut probe = x.probe(&[TOLD]);
    probe.tell("notify A|");
    service.wait_for(&["Notify"]);
    probe.wait_for(&["notice Notification(RequestId(1), Refused)"]);
    drop(bus);
    until("the program knows that the bus is gone", || {
        probe.tell("notify B|");
        probe.wait_for(&["Refused"]);
        service.child.try_wait().unwrap().is_some()
    });
    drop(probe);
    // Without a bus.
    let mut x = x;
    x.bus = None;
    let mut probe = x.probe(&[TOLD]);
    probe.tell("notify A|");
    probe.wait_for(&["notice Notification(RequestId(1), Refused)"]);
}

#[test]
fn a_sandbox_shows_them_with_the_portal() {
    let _alone = alone();
    let Some((x, _, mut service, _bus)) = with_service("portal-notes", &["portal"]) else {
        return;
    };
    let mut probe = x.probe(&[TOLD, ("FLATPAK_ID", "org.mosaic.Probe")]);
    probe.tell("notify Hello|AT&T <b>|Yes|No");
    let line = service.wait_for(&["AddNotification"]);
    let name = line.split('\'').nth(1).unwrap().to_owned();
    assert!(name.ends_with("-1"), "{line}");
    for part in [
        "'title': 'Hello'",
        "'body': 'AT&\\u2060T <\\u2060b>'",
        "'default-action': 'default'",
        "'buttons': [{'label': 'Yes', 'action': '0'}, {'label': 'No', 'action': '1'}]",
    ] {
        assert!(line.contains(part), "{part} in {line}");
    }
    probe.wait_for(&["notice Notification(RequestId(1), Shown)"]);
    probe.tell("renotify 1 Other|");
    service.wait_for(&[&format!("AddNotification ('{name}'")]);
    probe.wait_for(&["notice Notification(RequestId(1), Shown)"]);
    // One of another run.
    service.tell("click 123-1 default");
    service.tell(&format!("stranger click {name} default"));
    service.wait_for(&["tried"]);
    assert_eq!(probe.wait(&["notice"], SOON), None);
    service.tell(&format!("click {name} 0"));
    probe.wait_for(&["notice Notification(RequestId(1), Action(0))"]);
    service.wait_for(&[&format!("RemoveNotification ('{name}',)")]);
    probe.tell("notify Second|");
    probe.wait_for(&["notice Notification(RequestId(2), Shown)"]);
    probe.tell("withdraw 2");
    service.wait_for(&["RemoveNotification", "-2',)"]);
}

/// Waits until `list` has all of these, and returns it.
#[track_caller]
fn until_it_has(list: impl Fn() -> String, parts: &[&str]) -> String {
    let mut last = String::new();
    until(&format!("there is {parts:?}"), || {
        last = list();
        parts.iter().all(|part| last.contains(part))
    });
    last
}

#[test]
fn dunst_shows_them() {
    let _alone = alone();
    let Some(mut x) = x11::Desktop::start("dunst", true) else {
        return;
    };
    if !installed(&["dunst", "dunstctl", "dbus-daemon"]) {
        return;
    }
    let _bus = x.start_bus();
    let rules = "[global]\nmarkup=full\nmouse_left_click=do_action, close_current\n";
    std::fs::write(x.folder.join("dunstrc"), rules).unwrap();
    let mut command = x.command("dunst");
    command.arg("-config").arg(x.folder.join("dunstrc"));
    let _dunst = Running::start(&mut command);
    let ask = |words: &[&str]| {
        let result = x.command("dunstctl").args(words).output().unwrap();
        String::from_utf8_lossy(&result.stdout).into_owned()
    };
    until("dunst runs", || ask(&["count"]).contains("displayed"));
    let mut probe = x.probe(&[TOLD]);
    probe.tell("notify Hello|<b>bold</b> &lt; & more|Yes");
    probe.wait_for(&["RequestId(1), Shown"]);
    // A click runs the first action, which is the click on the notification itself.
    let search = "search --sync --onlyvisible --class Dunst";
    let click = "mousemove --window %1 40 20 click 1";
    x.hands(&[search, click].join(" ").split(' ').collect::<Vec<_>>());
    probe.wait_for(&["notice Notification(RequestId(1), Clicked)"]);
    // Its history has it as it was shown, with signs that have no meaning left.
    until_it_has(
        || ask(&["history"]),
        &["\"Hello\"", "&lt;b&gt;bold&lt;/b&gt; &amp;lt; &amp; more"],
    );
    probe.tell("notify Second|");
    probe.wait_for(&["RequestId(2), Shown"]);
    ask(&["close"]);
    probe.wait_for(&["notice Notification(RequestId(2), Closed)"]);
    probe.tell("notify Third|");
    probe.wait_for(&["RequestId(3), Shown"]);
    probe.tell("withdraw 3");
    until("it is gone", || ask(&["count", "displayed"]).trim() == "0");
}

#[test]
fn mako_shows_them() {
    let _alone = alone();
    let Some(mut sway) = wayland::Desktop::sway("mako", "") else {
        return;
    };
    if !installed(&["mako", "makoctl", "busctl", "dbus-daemon"]) {
        return;
    }
    let _bus = sway.start_bus();
    let _mako = Running::start(&mut sway.command("mako"));
    let ask = |words: &[&str]| {
        let status = sway.command("makoctl").args(words).status();
        assert!(status.unwrap().success(), "{words:?}");
    };
    // What `makoctl list` shows of them differs between versions.
    let list = || {
        let mut ask = sway.command("busctl");
        ask.args(["-j", "--user", "call", "org.freedesktop.Notifications"]);
        ask.args(["/fr/emersion/Mako", "fr.emersion.Mako"]);
        let result = ask.arg("ListNotifications").output().unwrap();
        String::from_utf8_lossy(&result.stdout).into_owned()
    };
    until("mako runs", || {
        let result = sway.command("makoctl").arg("list").status();
        result.is_ok_and(|s| s.success())
    });
    let mut probe = sway.probe(&[TOLD]);
    probe.tell("notify Hello|<b>bold</b> & more|Yes|No");
    probe.wait_for(&["RequestId(1), Shown"]);
    until_it_has(
        list,
        &[
            "\"Hello\"",
            "&lt;b&gt;bold&lt;/b&gt; &amp; more",
            "\"Yes\"",
            "\"No\"",
        ],
    );
    ask(&["invoke", "1"]);
    probe.wait_for(&["notice Notification(RequestId(1), Action(1))"]);
    probe.tell("notify Second|");
    probe.wait_for(&["RequestId(2), Shown"]);
    ask(&["invoke"]);
    probe.wait_for(&["notice Notification(RequestId(2), Clicked)"]);
    probe.tell("notify Third|");
    probe.wait_for(&["RequestId(3), Shown"]);
    ask(&["dismiss"]);
    probe.wait_for(&["notice Notification(RequestId(3), Closed)"]);
}
