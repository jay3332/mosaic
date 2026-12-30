//! evdev: each gamepad is a file in `/dev/input`. A thread sleeps until one of them has something to say.

use std::collections::BTreeMap;
use std::ffi::{CString, c_int, c_ulong};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::kinds::{MICROSOFT, kind_of};
use crate::shared::{Desk, Pad, Shake, with_triggers};
use crate::{Axes, News};

const FOLDER: &str = "/dev/input";
/// How often it looks whether anybody still waits.
const LOOK: c_int = 500;

// linux/input-event-codes.h
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const EV_FF: u16 = 0x15;
const SYN_REPORT: u16 = 0;
const SYN_DROPPED: u16 = 3;
const FF_RUMBLE: u16 = 0x50;
const BTN_SOUTH: u16 = 0x130;
const BTN_NORTH: u16 = 0x133;
const BTN_WEST: u16 = 0x134;
const BTN_LEFT_TRIGGER: u16 = 0x138;
const ABS_RX: usize = 3;
/// All axes up to the cross.
const AXES: usize = 18;

/// The kernel's `struct input_event`. The time isn't used.
type Event = libc::input_event;

/// Rings when a gamepad is to shake.
#[derive(Default)]
pub(crate) struct Bell(std::sync::OnceLock<Option<OwnedFd>>);

impl Bell {
    fn fd(&self) -> Option<&OwnedFd> {
        let made = self.0.get_or_init(|| {
            // SAFETY: it takes no pointers. What it gives is ours, if it isn't an error.
            unsafe {
                let fd = libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK);
                (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))
            }
        });
        made.as_ref()
    }

    pub fn ring(&self) {
        if let Some(fd) = self.fd() {
            let one = 1u64.to_ne_bytes();
            // SAFETY: so many bytes are there.
            unsafe { libc::write(fd.as_raw_fd(), one.as_ptr().cast(), one.len()) };
        }
    }

    fn silence(&self) {
        if let Some(fd) = self.fd() {
            let mut count = [0u8; 8];
            // SAFETY: there is room for so many bytes.
            unsafe { libc::read(fd.as_raw_fd(), count.as_mut_ptr().cast(), count.len()) };
        }
    }
}

pub(crate) fn begin(desk: &Arc<Desk>) {
    let own = Arc::clone(desk);
    let thread = std::thread::Builder::new().name("gamepads".into());
    if thread
        .stack_size(256 << 10)
        .spawn(move || watch(&own))
        .is_err()
    {
        desk.failed(News::Unsupported);
    }
}

/// Which axis is what. The kernel says how a gamepad is to be described, but there are two ways to say where the right stick is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Layout {
    /// Left x and y, right x and y.
    sticks: [usize; 4],
    triggers: [usize; 2],
    /// `BTN_X` and `BTN_Y` have the numbers of north and west, and some drivers take them by their letters.
    is_by_letter: bool,
}

impl Layout {
    pub fn of(has_axis: impl Fn(usize) -> bool, is_by_letter: bool) -> Self {
        let (right, triggers) = if has_axis(ABS_RX) {
            ([ABS_RX, 4], [2, 5])
        } else {
            // `ABS_BRAKE` and `ABS_GAS`.
            ([2, 5], [10, 9])
        };
        Self {
            sticks: [0, 1, right[0], right[1]],
            triggers,
            is_by_letter,
        }
    }

    /// The place of a button of the kernel.
    pub fn button(self, code: u16) -> Option<u32> {
        let code = match code {
            BTN_NORTH if self.is_by_letter => BTN_WEST,
            BTN_WEST if self.is_by_letter => BTN_NORTH,
            code => code,
        };
        Some(match code {
            BTN_SOUTH => 0,
            0x131 => 1,
            BTN_WEST => 2,
            BTN_NORTH => 3,
            0x136 => 4,
            0x137 => 5,
            BTN_LEFT_TRIGGER => 6,
            0x139 => 7,
            0x13a => 8,
            0x13b => 9,
            0x13d => 10,
            0x13e => 11,
            // The cross, where it isn't an axis.
            0x220..=0x223 => u32::from(code - 0x220) + 12,
            0x13c => 16,
            _ => return None,
        })
    }
}

/// How far an axis goes.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Range {
    pub least: i32,
    pub most: i32,
}

impl Range {
    /// From 0 to 1.
    fn part(self, value: i32) -> f64 {
        let whole = f64::from(self.most) - f64::from(self.least);
        if whole <= 0.0 {
            return 0.0;
        }
        ((f64::from(value) - f64::from(self.least)) / whole).clamp(0.0, 1.0)
    }
}

/// What the kernel has said about a gamepad.
#[derive(Clone, Debug)]
pub(crate) struct Raw {
    pub layout: Layout,
    /// By place, without the cross where that is an axis.
    pub buttons: u32,
    pub values: [i32; AXES],
    /// Those that it has.
    pub ranges: [Option<Range>; AXES],
}

impl Raw {
    pub fn axes(&self) -> Axes {
        let part = |at: usize| Some(self.ranges[at]?.part(self.values[at]));
        let sticks = (self.layout.sticks).map(|at| part(at).map_or(0.0, |part| part * 2.0 - 1.0));
        let mut held = self.buttons;
        let mut triggers = [0.0; 2];
        for (i, at) in self.layout.triggers.into_iter().enumerate() {
            // Some have only a button there.
            triggers[i] = part(at).unwrap_or(f64::from(held >> (6 + i) & 1));
        }
        // `ABS_HAT0X` and `ABS_HAT0Y`.
        for (at, less, more) in [(16, 14, 15), (17, 12, 13)] {
            if self.ranges[at].is_some() {
                held |= u32::from(self.values[at] < 0) << less;
                held |= u32::from(self.values[at] > 0) << more;
            }
        }
        Axes {
            sticks,
            triggers,
            held: with_triggers(held, triggers),
        }
    }

    /// Notes an event, and says whether the kernel has thrown some away.
    pub fn hear(&mut self, kind: u16, code: u16, value: i32) -> bool {
        match (kind, code) {
            (EV_KEY, _) => {
                if let Some(place) = self.layout.button(code) {
                    self.buttons &= !(1 << place);
                    self.buttons |= u32::from(value != 0) << place;
                }
            }
            (EV_ABS, _) if usize::from(code) < AXES => self.values[usize::from(code)] = value,
            (EV_SYN, SYN_DROPPED) => return true,
            _ => {}
        }
        false
    }
}

/// A request for the driver, as `_IOC` of the kernel makes it.
const fn request(way: u32, number: u32, size: usize) -> c_ulong {
    (way << 30 | (size as u32) << 16 | (b'E' as u32) << 8 | number) as c_ulong
}
const READ: u32 = 2;
const WRITE: u32 = 1;

/// Asks the driver for something, and gives how many bytes it is.
fn ask<T>(file: &File, number: u32, into: &mut T) -> Option<usize> {
    // SAFETY: the request says how much room there is.
    let count = unsafe {
        libc::ioctl(
            file.as_raw_fd(),
            request(READ, number, size_of::<T>()) as _,
            std::ptr::from_mut(into),
        )
    };
    usize::try_from(count).ok()
}

fn has_bit(bits: &[u8], at: u16) -> bool {
    let at = usize::from(at);
    bits.get(at / 8)
        .is_some_and(|byte| byte >> (at % 8) & 1 != 0)
}

struct Device {
    file: File,
    path: PathBuf,
    id: u64,
    raw: Raw,
    /// The number that the driver has given what shakes.
    effect: i16,
    pad: Pad,
}

impl Device {
    fn open(path: &Path, driver: &str) -> std::io::Result<Self> {
        let open = |can_write| {
            let mut options = OpenOptions::new();
            options.read(true).write(can_write);
            options.custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC);
            options.open(path)
        };
        let (file, can_write) = match open(true) {
            Ok(file) => (file, true),
            Err(_) => (open(false)?, false),
        };
        let mut id = [0u16; 4];
        ask(&file, 0x02, &mut id);
        let mut name = [0u8; 256];
        let count = ask(&file, 0x06, &mut name).unwrap_or(0).min(name.len());
        let name = String::from_utf8_lossy(&name[..count]);
        let name = name.trim_end_matches('\0').trim().to_owned();
        let [_, maker, ..] = id;

        let mut motors = [0u8; 16];
        ask(&file, 0x20 + u32::from(EV_FF), &mut motors);
        let mut axes = [0u8; 8];
        ask(&file, 0x20 + u32::from(EV_ABS), &mut axes);
        let has_axis = |at: usize| has_bit(&axes, at as u16);
        let layout = Layout::of(has_axis, driver == "xpad" || maker == MICROSOFT);
        let mut ranges = [None; AXES];
        for (at, range) in ranges.iter_mut().enumerate() {
            *range = has_axis(at).then(Range::default);
        }
        let mut device = Self {
            raw: Raw {
                layout,
                buttons: 0,
                values: [0; AXES],
                ranges,
            },
            // One that takes the same file later is another one.
            id: file.metadata()?.ino(),
            path: path.to_owned(),
            effect: -1,
            pad: Pad {
                kind: kind_of(maker, &name),
                name,
                can_rumble: can_write && has_bit(&motors, FF_RUMBLE),
                axes: Axes::default(),
            },
            file,
        };
        device.read_all();
        Ok(device)
    }

    /// Asks how everything is, because no event tells what was so before.
    fn read_all(&mut self) {
        let mut keys = [0u8; 96];
        ask(&self.file, 0x18, &mut keys);
        self.raw.buttons = 0;
        for code in BTN_SOUTH..0x224 {
            if has_bit(&keys, code)
                && let Some(place) = self.raw.layout.button(code)
            {
                self.raw.buttons |= 1 << place;
            }
        }
        for at in 0..AXES {
            if self.raw.ranges[at].is_none() {
                continue;
            }
            // `struct input_absinfo`: the value, the least, the most, and three more.
            let mut info = [0i32; 6];
            if ask(&self.file, 0x40 + at as u32, &mut info).is_some() {
                self.raw.values[at] = info[0];
                self.raw.ranges[at] = Some(Range {
                    least: info[1],
                    most: info[2],
                });
            }
        }
        self.pad.axes = self.raw.axes();
    }

    /// Reads what it has to say. False if it is gone.
    fn listen(&mut self, desk: &Desk) -> bool {
        const SIZE: usize = size_of::<Event>();
        let mut bytes = [0u8; SIZE * 64];
        loop {
            let count = match self.file.read(&mut bytes) {
                Ok(0) => return false,
                Ok(count) => count,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return error.kind() == ErrorKind::WouldBlock,
            };
            for bytes in bytes[..count].as_chunks::<SIZE>().0 {
                // SAFETY: the kernel gives whole events, which are only numbers.
                let event = unsafe { bytes.as_ptr().cast::<Event>().read_unaligned() };
                if self.raw.hear(event.type_, event.code, event.value) {
                    self.read_all();
                    desk.moved(self.id, self.pad.axes);
                } else if (event.type_, event.code) == (EV_SYN, SYN_REPORT) {
                    self.pad.axes = self.raw.axes();
                    desk.moved(self.id, self.pad.axes);
                }
            }
        }
    }

    fn shake(&mut self, shake: Shake) {
        /// How large the part is that is different for each kind.
        const WORDS: usize = if usize::BITS == 64 { 4 } else { 7 };
        /// `struct ff_effect`
        #[repr(C)]
        struct Effect {
            kind: u16,
            id: i16,
            direction: u16,
            trigger: [u16; 2],
            length: u16,
            delay: u16,
            motors: Motors,
        }
        #[repr(C)]
        union Motors {
            rumble: [u16; 2],
            room: [usize; WORDS],
        }
        let force = |part: f64| (part.clamp(0.0, 1.0) * f64::from(u16::MAX)) as u16;
        let mut effect = Effect {
            kind: FF_RUMBLE,
            // With -1 it gets a number, which it keeps.
            id: self.effect,
            direction: 0,
            trigger: [0; 2],
            length: shake.ms.clamp(0.0, 32767.0) as u16,
            delay: 0,
            motors: Motors { room: [0; WORDS] },
        };
        effect.motors.rumble = [force(shake.strong), force(shake.weak)];
        // SAFETY: it is laid out as the driver wants it.
        let done = unsafe {
            libc::ioctl(
                self.file.as_raw_fd(),
                request(WRITE, 0x80, size_of::<Effect>()) as _,
                &raw mut effect,
            )
        };
        if done < 0 {
            return;
        }
        self.effect = effect.id;
        // SAFETY: an event is only numbers.
        let mut play: Event = unsafe { std::mem::zeroed() };
        (play.type_, play.code, play.value) = (EV_FF, effect.id as u16, 1);
        // SAFETY: it has so many bytes, and is `repr(C)` without room in between.
        let bytes = unsafe {
            std::slice::from_raw_parts((&raw const play).cast::<u8>(), size_of::<Event>())
        };
        // If it is gone, the next look finds that out.
        let _ = self.file.write_all(bytes);
    }
}

/// Whether the kernel's text about the keys of something has the lowest button of a gamepad. It has a number for each `long`, the highest first.
pub(crate) fn is_gamepad(keys: &str) -> bool {
    let bits = usize::BITS as usize;
    let word = keys
        .split_whitespace()
        .rev()
        .nth(usize::from(BTN_SOUTH) / bits);
    let word = word.and_then(|word| usize::from_str_radix(word, 16).ok());
    word.is_some_and(|word| word >> (usize::from(BTN_SOUTH) % bits) & 1 != 0)
}

/// The names of the files of all gamepads, and of their drivers. It opens nothing, so it finds also those that may not be read.
fn gamepads() -> Vec<(PathBuf, String)> {
    let files = fs::read_dir(FOLDER).into_iter().flatten().flatten();
    let found = files.filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        name.strip_prefix("event")?;
        let about = Path::new("/sys/class/input").join(&name).join("device");
        let keys = fs::read_to_string(about.join("capabilities/key")).ok()?;
        let driver = fs::read_link(about.join("device/driver")).unwrap_or_default();
        let driver = driver.file_name().unwrap_or_default().to_string_lossy();
        is_gamepad(&keys).then(|| (file.path(), driver.into_owned()))
    });
    found.collect()
}

/// Hears of files that come and whose rights change: udev gives them a moment after they are there.
fn watch_folder() -> Option<OwnedFd> {
    let folder = CString::new(FOLDER).ok()?;
    // SAFETY: the path is a text of C, and what it gives is ours.
    unsafe {
        let fd = libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK);
        let fd = (fd >= 0).then(|| OwnedFd::from_raw_fd(fd))?;
        let what = libc::IN_CREATE | libc::IN_ATTRIB;
        (libc::inotify_add_watch(fd.as_raw_fd(), folder.as_ptr(), what) >= 0).then_some(fd)
    }
}

/// Opens what is new. Notes whether one may not be read.
fn look(devices: &mut Vec<Device>, is_refused: &mut bool, desk: &Desk) {
    let mut refuses = false;
    for (path, driver) in gamepads() {
        if devices.iter().any(|device| device.path == path) {
            continue;
        }
        match Device::open(&path, &driver) {
            Ok(device) => devices.push(device),
            Err(error) => refuses |= error.kind() == ErrorKind::PermissionDenied,
        }
    }
    say(devices, desk);
    if refuses && !std::mem::replace(is_refused, true) {
        desk.failed(News::Refused);
    }
}

fn say(devices: &[Device], desk: &Desk) {
    let here = devices.iter().map(|device| (device.id, device.pad.clone()));
    desk.found(here.collect::<BTreeMap<_, _>>());
}

/// The thread.
fn watch(desk: &Desk) {
    let folder = watch_folder();
    let (mut devices, mut is_refused) = (Vec::new(), false);
    look(&mut devices, &mut is_refused, desk);
    while desk.goes_on() {
        let none: RawFd = -1;
        let bell = desk.bell.fd().map_or(none, AsRawFd::as_raw_fd);
        let changes = folder.as_ref().map_or(none, AsRawFd::as_raw_fd);
        let files = devices.iter().map(|device| device.file.as_raw_fd());
        let mut all: Vec<_> = [bell, changes]
            .into_iter()
            .chain(files)
            .map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        // SAFETY: there are so many of them. Those with -1 are left out.
        let count = unsafe { libc::poll(all.as_mut_ptr(), all.len() as _, LOOK) };
        if count <= 0 {
            continue;
        }
        if all[0].revents != 0 {
            desk.bell.silence();
            for shake in desk.shakes() {
                let device = devices.iter_mut().find(|device| device.id == shake.device);
                if let Some(device) = device {
                    device.shake(shake);
                }
            }
        }
        let mut place = 2;
        let before = devices.len();
        devices.retain_mut(|device| {
            let is_told = all[place].revents != 0;
            place += 1;
            !is_told || device.listen(desk)
        });
        if devices.len() != before {
            say(&devices, desk);
        }
        if all[1].revents != 0
            && let Some(folder) = &folder
        {
            let mut names = [0u8; 4096];
            // SAFETY: there is room for so many bytes. Only that something has changed counts.
            while unsafe { libc::read(folder.as_raw_fd(), names.as_mut_ptr().cast(), names.len()) }
                > 0
            {}
            look(&mut devices, &mut is_refused, desk);
        }
    }
}
