//! Wayland servers without a display.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

pub use super::wayland_user::User;
use super::*;

pub const SCREEN: (u32, u32) = (1000, 700);
/// Where windows open.
pub const LEFT: usize = 100;
pub const TOP: usize = 80;

/// A server without a display, and a folder of its own.
pub struct Desktop {
    pub folder: Folder,
    /// The address of a message bus.
    pub bus: Option<String>,
    socket: &'static str,
    _server: Running,
}

/// So that nothing of the desktop the tests run on is touched.
pub fn isolated(program: impl AsRef<std::ffi::OsStr>, folder: &Folder) -> Command {
    let mut command = Command::new(program);
    command
        .env("XDG_RUNTIME_DIR", &folder.0)
        .env("SWAYSOCK", folder.join("sway.sock"))
        .env("HOME", &folder.0)
        .env("GSETTINGS_BACKEND", "memory")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env_remove("AT_SPI_BUS_ADDRESS")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY");
    command
}

impl Desktop {
    /// Starts a message bus for the programs on this desktop.
    pub fn start_bus(&mut self) -> Running {
        let (bus, address) = bus::start(&self.folder);
        self.bus = Some(address);
        bus
    }

    /// Runs a server that is made with wlroots.
    pub fn start(folder: Folder, program: &str, socket: &'static str) -> Self {
        let mut command = isolated(program, &folder);
        command
            .arg(if program == "sway" { "-c" } else { "-C" })
            .arg(folder.join(if program == "sway" { "config" } else { "" }))
            .env("WLR_BACKENDS", "headless")
            .env("WLR_RENDERER", "pixman")
            .env("WLR_LIBINPUT_NO_DEVICES", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let server = Running::start(&mut command);
        until("the server starts", || folder.join(socket).exists());
        Self {
            folder,
            bus: None,
            socket,
            _server: server,
        }
    }

    /// Sway, with these lines of configuration besides ours.
    pub fn sway(name: &str, more: &str) -> Option<Self> {
        if !installed(&["sway", "swaymsg", "grim"]) {
            return None;
        }
        let folder = Folder::new(name);
        let config = format!(
            "output HEADLESS-1 mode {}x{}@60Hz bg #204060 solid_color\n\
             default_floating_border none\nxwayland disable\nseat * hide_cursor 0\n\
             for_window [app_id=\".*\"] floating enable, border none, move position {LEFT} {TOP}\n{more}\n",
            SCREEN.0, SCREEN.1
        );
        std::fs::write(folder.join("config"), config).unwrap();
        let sway = Self::start(folder, "sway", "wayland-1");
        until("sway takes commands", || {
            sway.folder.join("sway.sock").exists()
        });
        Some(sway)
    }

    pub fn socket(&self) -> PathBuf {
        self.folder.join(self.socket)
    }

    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = isolated(program, &self.folder);
        command.env("WAYLAND_DISPLAY", self.socket);
        if let Some(bus) = &self.bus {
            command.env("DBUS_SESSION_BUS_ADDRESS", bus);
        }
        command
    }

    pub fn probe(&self, variables: &[(&str, &str)]) -> Probe {
        let mut probe = Probe::start(self.command(probe_path("")), variables);
        probe.wait_for(&["frame 1 "]);
        // Until it is on the screen.
        std::thread::sleep(Duration::from_millis(150));
        probe
    }

    pub fn tell(&self, words: &[&str]) {
        output(self.command("swaymsg").args(words));
    }

    pub fn screenshot(&self) -> Image {
        let file = self.folder.join("shot.ppm");
        output(self.command("grim").args(["-t", "ppm"]).arg(&file));
        Image::read(&file)
    }

    #[track_caller]
    pub fn shows_probe(&self, place: Place, pointer: Option<(usize, usize)>) {
        shows_probe(|| self.screenshot(), place, pointer);
    }

    /// Screenshots until one is right, because a frame may still be on its way.
    #[track_caller]
    pub fn shows(&self, what: &str, is: impl Fn(&Image) -> bool) {
        until(what, || is(&self.screenshot()));
    }
}

pub fn at(x: u32, y: u32) -> (u32, u32) {
    (LEFT as u32 + x, TOP as u32 + y)
}

/// Sway notices the keyboard, and gives the window the focus, with the first key.
pub fn focus(user: &mut User, probe: &mut Probe) {
    until("the window hears keys", || {
        user.tap(42);
        probe
            .wait(
                &["pressed: false, named: Shift"],
                Duration::from_millis(500),
            )
            .is_some()
    });
}
