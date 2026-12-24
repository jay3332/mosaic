//! An X server without a display, and the user's hands there.

use std::process::{Command, Stdio};
use std::time::Duration;

use super::*;

/// Where the tests put the window.
pub const LEFT: usize = 100;
pub const TOP: usize = 80;

/// A server without a display, and a folder of its own.
pub struct Desktop {
    pub folder: Folder,
    display: String,
    /// The address of a message bus.
    pub bus: Option<String>,
    manager: Option<Running>,
    _server: Running,
}

impl Desktop {
    /// Starts a message bus for the programs on this desktop.
    pub fn start_bus(&mut self) -> Running {
        let (bus, address) = bus::start(&self.folder);
        self.bus = Some(address);
        bus
    }

    /// Starts a server, with a window manager if one is needed.
    pub fn start(name: &str, managed: bool) -> Option<Self> {
        if !installed(&["Xvfb", "xdotool", "import"]) || (managed && !installed(&["openbox"])) {
            return None;
        }
        let folder = Folder::new(name);
        // It picks a free number and prints it when it is ready.
        let mut command = Command::new("Xvfb");
        command
            .args([
                "-displayfd",
                "1",
                "-screen",
                "0",
                "1000x700x24",
                "-noreset",
                "-nolisten",
                "tcp",
            ])
            // Milliseconds before a key that is held repeats, and between repetitions.
            .args(["-ardelay", "300", "-arinterval", "40"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut server = Running::start(&mut command);
        let mut desktop = Self {
            folder,
            display: format!(":{}", server.first_line()),
            bus: None,
            manager: None,
            _server: server,
        };
        desktop.hands(&["mousemove", "900", "600"]);
        if managed {
            let mut command = desktop.command("openbox");
            command.stdout(Stdio::null()).stderr(Stdio::null());
            desktop.manager = Some(Running::start(&mut command));
            until("openbox starts", || {
                let is = desktop
                    .command("xprop")
                    .args(["-root", "_NET_CLIENT_LIST"])
                    .output();
                is.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("window id"))
            });
            // Windows that appear while it looks for those of before are lost.
            std::thread::sleep(Duration::from_millis(300));
        }
        Some(desktop)
    }

    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .env("DISPLAY", &self.display)
            .env("HOME", &self.folder.0)
            .env("XDG_RUNTIME_DIR", &self.folder.0)
            .env("LC_ALL", "C.UTF-8")
            .env("GSETTINGS_BACKEND", "memory")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .env_remove("AT_SPI_BUS_ADDRESS")
            .env_remove("XMODIFIERS")
            .env_remove("WAYLAND_DISPLAY");
        if let Some(bus) = &self.bus {
            command.env("DBUS_SESSION_BUS_ADDRESS", bus);
        }
        command
    }

    /// The user's hands.
    #[track_caller]
    pub fn hands(&self, words: &[&str]) -> String {
        output(self.command("xdotool").args(words))
    }

    /// Starts the probe, waits until it is there, and puts it where it is expected.
    pub fn probe(&self, variables: &[(&str, &str)]) -> Probe {
        let mut probe = Probe::start(self.command(probe_path("")), variables);
        probe.wait_for(&["frame 1 "]);
        let window = self.window();
        self.hands(&[
            "windowmove",
            "--sync",
            &window,
            &LEFT.to_string(),
            &TOP.to_string(),
        ]);
        if self.manager.is_none() {
            self.hands(&["windowfocus", "--sync", &window]);
        }
        // It may have had the focus before its first frame.
        probe.read = 0;
        probe.wait_for(&["Focus(true)"]);
        // Openbox puts the frame there, not the content.
        until("the window is moved", || {
            let place = self.hands(&["getwindowgeometry", "--shell", &window]);
            place.contains(&format!("X={LEFT}\nY={TOP}\n")) || self.manager.is_some()
        });
        probe
    }

    pub fn window(&self) -> String {
        let words = ["search", "--sync", "--onlyvisible", "--name", "^Probe 1$"];
        let mut found = None;
        // It gives up when a window of somebody else goes away while it looks at all of them.
        until("xdotool finds the window", || {
            let result = self.command("xdotool").args(words).output().unwrap();
            let windows = String::from_utf8_lossy(&result.stdout);
            found = windows.lines().next().map(str::to_owned);
            result.status.success() && found.is_some()
        });
        found.unwrap()
    }

    pub fn screenshot(&self) -> Image {
        let file = self.folder.join("shot.ppm");
        let target = format!("ppm:{}", file.display());
        output(
            self.command("import")
                .args(["-window", "root", "-depth", "8", &target]),
        );
        Image::read(&file)
    }

    #[track_caller]
    pub fn shows_probe(&self, place: Place, pointer: Option<(usize, usize)>) {
        shows_probe(|| self.screenshot(), place, pointer);
    }
}
