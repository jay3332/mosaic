//! What a program on Linux hears of sleep and of the end of the session, from services that the tests play, and from signals.
#![cfg(all(target_os = "linux", feature = "x11", feature = "wayland"))]

mod support;

use std::os::unix::process::ExitStatusExt as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use support::bus::python;
use support::*;

/// A desktop with these services. The bus comes last, because the others end with it.
fn with_services(name: &str, who: &[&str]) -> Option<(x11::Desktop, Probe, Running)> {
    let mut x = x11::Desktop::start(name, false)?;
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/support/session.py");
    let python = python(&script).filter(|_| installed(&["dbus-daemon"]))?;
    let bus = x.start_bus();
    let mut command = x.command(python);
    command.arg(script).args(who);
    let mut services = Probe::run(command);
    let names = who.iter().filter(|word| **word != "refuse");
    names.for_each(|_| drop(services.wait_for(&["ready"])));
    Some((x, services, bus))
}

/// The probe, for which the bus of the session is also the one of the computer.
fn probe(x: &x11::Desktop, session: &str, more: &[(&str, &str)]) -> Probe {
    let system = (
        "DBUS_SYSTEM_BUS_ADDRESS",
        x.bus.as_deref().unwrap_or("unix:path=/none"),
    );
    let own = [system, ("PROBE_SESSION", session)];
    x.probe(&[&own, more].concat())
}

/// Longer than what the program does with it needs.
const SOON: Duration = Duration::from_millis(400);

#[test]
fn the_computer_waits_with_sleep_until_the_program_has_saved() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("sleep", &["logind"]) else {
        return;
    };
    let mut probe = probe(&x, "300", &[]);
    services.wait_for(&["Inhibit ('sleep:shutdown', 'Probe', ", ", 'delay')"]);
    assert_eq!(services.wait(&["released"], SOON), None);
    for _ in 0..2 {
        let start = Instant::now();
        services.tell("sleep");
        services.wait_for(&["released"]);
        assert!(start.elapsed() >= Duration::from_millis(300));
        probe.wait_for(&["notice Sleep"]);
        probe.wait_for(&["saved"]);
        assert_eq!(services.wait(&["Inhibit"], SOON), None);
        services.tell("wake");
        probe.wait_for(&["notice Wake"]);
        services.wait_for(&["Inhibit"]);
    }
    // Switching it off is called off once.
    services.tell("off");
    probe.wait_for(&["notice Ending"]);
    services.wait_for(&["released"]);
    services.tell("on");
    services.wait_for(&["Inhibit"]);
    services.tell("off");
    probe.wait_for(&["notice Ending"]);
    services.wait_for(&["released"]);
    // It goes on until somebody ends it.
    assert!(probe.child.try_wait().unwrap().is_none());
}

#[test]
fn only_the_services_themselves_are_believed() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("strangers", &["logind", "gnome"]) else {
        return;
    };
    let mut probe = probe(&x, "1", &[]);
    services.wait_for(&["RegisterClient"]);
    for what in ["sleep", "off", "end", "stop"] {
        services.tell(&format!("stranger {what}"));
        services.wait_for(&["tried"]);
    }
    assert_eq!(probe.wait(&["notice"], SOON), None);
    services.tell("sleep");
    probe.wait_for(&["notice Sleep"]);
}

#[test]
fn session_managers_wait_until_the_program_has_saved() {
    let _alone = alone();
    for manager in ["gnome", "xfce"] {
        let Some((x, mut services, _bus)) = with_services("manager", &[manager, "logind"]) else {
            return;
        };
        let mut probe = probe(&x, "300", &[]);
        services.wait_for(&["RegisterClient ('org.mosaic.Probe', '')"]);
        services.tell("query");
        services.wait_for(&["EndSessionResponse (True, '')"]);
        assert_eq!(probe.wait(&["notice"], SOON), None);
        services.tell("cancel");
        services.tell("query");
        services.wait_for(&["EndSessionResponse (True, '')"]);
        let start = Instant::now();
        services.tell("end");
        probe.wait_for(&["notice Ending"]);
        services.wait_for(&["EndSessionResponse (True, '')"]);
        assert!(start.elapsed() >= Duration::from_millis(300));
        probe.wait_for(&["saved"]);
        // The program hears it once, whoever else says it.
        services.tell("off");
        assert_eq!(probe.wait(&["notice"], SOON), None);
        services.tell("stop");
        until("it ends", || probe.child.try_wait().unwrap().is_some());
        assert!(probe.child.wait().unwrap().success());
    }
}

#[test]
fn a_sandbox_hears_of_the_end_from_the_portal() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("portal-session", &["portal"]) else {
        return;
    };
    let mut probe = probe(&x, "1", &[("FLATPAK_ID", "org.mosaic.Probe")]);
    services.wait_for(&["CreateMonitor", "mosaic_session"]);
    services.tell("state 2");
    services.wait_for(&["QueryEndResponse", "/session/", "/mosaic_session"]);
    services.tell("state 1");
    assert_eq!(probe.wait(&["notice"], SOON), None);
    services.tell("state 3");
    probe.wait_for(&["notice Ending"]);
}

#[test]
fn the_screen_stays_on() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("saver", &["saver", "portal"]) else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1")]);
    probe.tell("awake off");
    probe.tell("awake on");
    probe.tell("awake on");
    services.wait_for(&["Inhibit ('Probe', "]);
    assert_eq!(services.wait(&["Inhibit"], SOON), None);
    probe.tell("awake off");
    services.wait_for(&["UnInhibit (7,)"]);
    // It is let go again although nobody has said yet that it stays on.
    probe.tell("awake on");
    probe.tell("awake off");
    services.wait_for(&["Inhibit ('Probe', "]);
    services.wait_for(&["UnInhibit (7,)"]);
    assert_eq!(probe.wait(&["notice"], SOON), None);
}

#[test]
fn the_portal_keeps_the_screen_on_in_a_sandbox() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("portal-saver", &["portal"]) else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1"), ("FLATPAK_ID", "org.mosaic.Probe")]);
    probe.tell("awake on");
    services.wait_for(&["Inhibit ('', 8, "]);
    probe.tell("awake off");
    services.wait_for(&["Close"]);
}

#[test]
fn nobody_keeps_the_screen_on() {
    let _alone = alone();
    for (services, sandbox, why) in [
        (&["logind"][..], None, "Unsupported"),
        (&["portal", "refuse"], Some("org.mosaic.Probe"), "Refused"),
    ] {
        let Some((x, _services, _bus)) = with_services("no-saver", services) else {
            return;
        };
        let told = [("PROBE_TOLD", "1")].into_iter();
        let all: Vec<_> = told.chain(sandbox.map(|id| ("FLATPAK_ID", id))).collect();
        let mut probe = x.probe(&all);
        probe.tell("awake on");
        probe.wait_for(&[&format!("notice NotAwake({why})")]);
    }
}

#[test]
fn geoclue_tells_where_the_computer_is() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("geoclue", &["geoclue"]) else {
        return;
    };
    let mut probe = probe(&x, "0", &[("PROBE_TOLD", "1")]);
    probe.tell("whereabouts rough");
    services.wait_for(&["DesktopId = org.mosaic.Probe"]);
    services.wait_for(&["RequestedAccuracyLevel = 5"]);
    services.wait_for(&["Start"]);
    probe.wait_for(&["notice LocationAllowed(Ok(()))"]);
    // What comes before the program wants it isn't lost.
    services.tell("place 59.3 18.1 300");
    std::thread::sleep(SOON / 4);
    probe.tell("locate rough");
    probe.wait_for(&["place 59.3 18.1 300"]);
    services.tell("stranger place 1 2 3");
    services.wait_for(&["tried"]);
    services.tell("place 59.4 18.2 20");
    probe.wait_for(&["place 59.4 18.2 20"]);
    probe.tell("locate exact");
    services.wait_for(&["Stop"]);
    services.wait_for(&["RequestedAccuracyLevel = 8"]);
    probe.tell("locate off");
    services.wait_for(&["Stop"]);
    services.tell("place 59.5 18.3 20");
    assert_eq!(probe.wait(&["place"], SOON), None);
    // Nothing goes on after a question that nobody has followed up.
    probe.tell("whereabouts exact");
    probe.wait_for(&["notice LocationAllowed(Ok(()))"]);
    services.wait_for(&["Stop"]);
}

#[test]
fn the_portal_tells_a_place_in_a_sandbox() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("portal-place", &["portal"]) else {
        return;
    };
    let mut probe = x.probe(&[("PROBE_TOLD", "1"), ("FLATPAK_ID", "org.mosaic.Probe")]);
    probe.tell("whereabouts exact");
    services.wait_for(&["CreateSession", "'accuracy': 5"]);
    probe.wait_for(&["notice LocationAllowed(Ok(()))"]);
    probe.tell("locate exact");
    services.tell("place -33.9 151.2 10");
    probe.wait_for(&["place -33.9 151.2 10"]);
    probe.tell("locate off");
    services.wait_for(&["Close"]);
}

#[test]
fn nobody_tells_where_the_computer_is() {
    let _alone = alone();
    for (services, sandbox, why) in [
        (&["logind"][..], None, "Unsupported"),
        (&["geoclue", "refuse"], None, "Refused"),
        (&["portal", "refuse"], Some("org.mosaic.Probe"), "Refused"),
    ] {
        let Some((x, _services, _bus)) = with_services("no-place", services) else {
            return;
        };
        let told = [("PROBE_TOLD", "1")].into_iter();
        let all: Vec<_> = told.chain(sandbox.map(|id| ("FLATPAK_ID", id))).collect();
        let mut probe = probe(&x, "0", &all);
        probe.tell("whereabouts rough");
        probe.wait_for(&[&format!("notice LocationAllowed(Err({why}))")]);
        probe.tell("locate rough");
        probe.wait_for(&[&format!("notice Location(Err({why}))")]);
    }
}

/// As at the end of a login: the first asks, and the second comes right after it.
#[test]
fn signals_end_a_program_after_it_has_saved() {
    let _alone = alone();
    let Some(x) = x11::Desktop::start("signals", false) else {
        return;
    };
    let send = |probe: &Probe, signal| {
        // SAFETY: a signal to a child that hasn't been waited for.
        unsafe { libc::kill(probe.child.id() as i32, signal) };
    };
    let mut one = probe(&x, "300", &[]);
    send(&one, libc::SIGTERM);
    send(&one, libc::SIGHUP);
    one.wait_for(&["notice Ending"]);
    one.wait_for(&["saved"]);
    assert!(one.child.wait().unwrap().success());
    assert_eq!(
        one.lines().iter().filter(|l| *l == "notice Ending").count(),
        1
    );
    // One that hangs is ended by a second one.
    let mut hangs = probe(&x, "60000", &[]);
    send(&hangs, libc::SIGTERM);
    hangs.wait_for(&["notice Ending"]);
    send(&hangs, libc::SIGTERM);
    assert_eq!(hangs.child.wait().unwrap().signal(), Some(libc::SIGTERM));
    // Who doesn't ask for it is ended as always.
    let mut other = probe(&x, "0", &[]);
    send(&other, libc::SIGTERM);
    assert_eq!(other.child.wait().unwrap().signal(), Some(libc::SIGTERM));
    assert!(!other.lines().iter().any(|l| l.starts_with("notice")));
}

#[test]
fn the_end_of_the_display_server_is_the_end_of_the_session() {
    let _alone = alone();
    let mut probes = Vec::new();
    if let Some(x) = x11::Desktop::start("gone-x11", false) {
        probes.push(probe(&x, "1", &[]));
    }
    if let Some(sway) = wayland::Desktop::sway("gone-sway", "") {
        probes.push(sway.probe(&[("PROBE_SESSION", "1")]));
    }
    for mut probe in probes {
        probe.wait_for(&["notice Ending"]);
        probe.wait_for(&["saved"]);
        probe.finish_without_a_desktop();
    }
}

/// Nobody is asked, and nobody waits for the program.
#[test]
fn nothing_happens_when_nobody_asks() {
    let _alone = alone();
    let Some((x, mut services, _bus)) = with_services("no-session", &["logind", "gnome"]) else {
        return;
    };
    let mut probe = probe(&x, "0", &[]);
    assert_eq!(services.wait(&["("], SOON), None);
    services.tell("sleep");
    services.tell("off");
    assert_eq!(probe.wait(&["notice"], SOON), None);
}
