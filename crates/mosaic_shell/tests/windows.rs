//! The probe on Windows, or in Wine. It opens windows on the desktop and moves the real pointer.
//!
//! In Wine: `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test --target x86_64-pc-windows-gnu`.
#![cfg(windows)]

mod support;

use std::path::PathBuf;
use std::process::Command;
use std::ptr::null_mut;
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};
use windows_sys::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::Pointer::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use support::*;

/// Where the tests put the content.
const LEFT: i32 = 200;
const TOP: i32 = 150;
const CF_UNICODETEXT: u32 = 13;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn in_wine() -> bool {
    // SAFETY: strings that end with zero. The function is only looked for.
    unsafe {
        GetProcAddress(
            LoadLibraryA(c"ntdll.dll".as_ptr().cast()),
            c"wine_get_version".as_ptr().cast(),
        )
        .is_some()
    }
}

/// The visible windows of a process, those in front first.
fn windows(process: u32) -> Vec<HWND> {
    unsafe extern "system" fn found(window: HWND, list: LPARAM) -> i32 {
        // SAFETY: `list` is the vector below.
        let (process, list) = unsafe { &mut *(list as *mut (u32, Vec<HWND>)) };
        let mut owner = 0;
        // SAFETY: the window comes from the system.
        unsafe {
            GetWindowThreadProcessId(window, &raw mut owner);
            if owner == *process && IsWindowVisible(window) != 0 {
                list.push(window);
            }
        }
        1
    }
    let mut data = (process, Vec::new());
    // SAFETY: the function has the right type, and the data lives long enough.
    unsafe { EnumWindows(Some(found), &raw mut data as LPARAM) };
    data.1
}

/// A window of the probe.
struct Desktop {
    probe: Probe,
    window: HWND,
    scale: f32,
}

impl Desktop {
    fn start(variables: &[(&str, &str)]) -> Self {
        // SAFETY: no pointers. All places are in real pixels.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // Away from the window.
        move_to(5, 5);
        let mut probe = Probe::start(Command::new(probe_path(".exe")), variables);
        probe.wait_for(&["frame 1 "]);
        let process = probe.child.id();
        until("the window is there", || !windows(process).is_empty());
        let window = windows(process)[0];
        // SAFETY: the window exists.
        let scale = unsafe { GetDpiForWindow(window) } as f32 / 96.0;
        let this = Self {
            probe,
            window,
            scale,
        };
        this.place(None);
        this.front();
        this
    }

    fn px(&self, v: f32) -> i32 {
        (v * self.scale).round() as i32
    }

    /// Moves the content to where it is expected, and changes its size.
    fn place(&self, size: Option<(i32, i32)>) {
        // SAFETY: the window exists, and the structures are valid.
        unsafe {
            let (mut outer, mut inner, mut origin): (RECT, RECT, POINT) = std::mem::zeroed();
            GetWindowRect(self.window, &raw mut outer);
            GetClientRect(self.window, &raw mut inner);
            ClientToScreen(self.window, &raw mut origin);
            let (width, height) = size.unwrap_or((inner.right, inner.bottom));
            let extra = (
                outer.right - outer.left - inner.right,
                outer.bottom - outer.top - inner.bottom,
            );
            SetWindowPos(
                self.window,
                HWND_TOPMOST,
                LEFT - (origin.x - outer.left),
                TOP - (origin.y - outer.top),
                width + extra.0,
                height + extra.1,
                SWP_NOACTIVATE,
            );
        }
    }

    /// Gives it the keyboard.
    fn front(&self) {
        until("the window is in front", || {
            // SAFETY: the window exists.
            unsafe {
                SetForegroundWindow(self.window);
                if GetForegroundWindow() == self.window {
                    return true;
                }
            }
            // Only programs that the user has just used may do it.
            press(VK_MENU);
            false
        });
        std::thread::sleep(Duration::from_millis(100));
    }

    /// The size of the content.
    fn size(&self) -> (i32, i32) {
        // SAFETY: the window exists, and the rectangle is valid.
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(self.window, &raw mut r);
            (r.right, r.bottom)
        }
    }

    #[track_caller]
    fn shows_probe(&self, pointer: Option<(usize, usize)>) {
        let (width, height) = self.size();
        // Windows 11 rounds the corners of windows.
        let corner = |x: usize, y: usize| {
            let near = |v: usize, n: i32| v < 12 || v + 12 >= n as usize;
            near(x, width) && near(y, height)
        };
        let end = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let image = screenshot(LEFT, TOP, width, height);
            let wrong = (0..image.width * image.height)
                .map(|i| (i % image.width, i / image.width))
                .find(|&(x, y)| {
                    let hidden = pointer
                        .is_some_and(|p| p.0.abs_diff(x) <= 48 && p.1.abs_diff(y) <= 48)
                        || corner(x, y);
                    !hidden && image.at(x, y) != color(x, y, image.width, image.height)
                });
            let Some((x, y)) = wrong else { return };
            if std::time::Instant::now() >= end {
                image.keep("wrong");
                panic!("{:?} at {x}, {y}", image.at(x, y));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The processor time it has used, in milliseconds.
    fn used(&self) -> f64 {
        use std::os::windows::io::AsRawHandle as _;
        // SAFETY: the process exists, and the times are valid for writing.
        unsafe {
            let mut t: [FILETIME; 4] = std::mem::zeroed();
            let [a, b, kernel, user] = &mut t;
            GetProcessTimes(self.probe.child.as_raw_handle(), a, b, kernel, user);
            let ms = |t: &FILETIME| {
                (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) as f64 / 10_000.0
            };
            ms(kernel) + ms(user)
        }
    }
}

/// What the desktop shows.
fn screenshot(x: i32, y: i32, width: i32, height: i32) -> Image {
    // SAFETY: everything is freed again, and there is room for all pixels.
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let before = SelectObject(dc, bitmap);
        BitBlt(dc, 0, 0, width, height, screen, x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(dc, before);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = vec![[0u8; 4]; (width * height) as usize];
        GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr().cast(),
            &raw mut info,
            DIB_RGB_COLORS,
        );
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        Image {
            width: width as usize,
            height: height as usize,
            rgb: pixels.iter().map(|&[b, g, r, _]| [r, g, b]).collect(),
        }
    }
}

fn move_to(x: i32, y: i32) {
    // SAFETY: no pointers.
    unsafe { SetCursorPos(x, y) };
}

fn mouse(flags: u32, data: i32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data as u32,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: one input.
    assert_eq!(
        unsafe { SendInput(1, &raw const input, size_of::<INPUT>() as i32) },
        1
    );
    std::thread::sleep(Duration::from_millis(5));
}

fn key(key: VIRTUAL_KEY, unicode: u16, flags: u32) {
    // SAFETY: no pointers.
    let scan = if flags & KEYEVENTF_UNICODE == 0 {
        // SAFETY: no pointers.
        unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC) as u16 }
    } else {
        unicode
    };
    let extended = matches!(
        key,
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_DELETE | VK_INSERT
    );
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: scan,
                dwFlags: flags | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: one input.
    assert_eq!(
        unsafe { SendInput(1, &raw const input, size_of::<INPUT>() as i32) },
        1
    );
    std::thread::sleep(Duration::from_millis(5));
}

fn press(k: VIRTUAL_KEY) {
    key(k, 0, 0);
    key(k, 0, KEYEVENTF_KEYUP);
}

fn with(held: VIRTUAL_KEY, k: VIRTUAL_KEY) {
    key(held, 0, 0);
    press(k);
    key(held, 0, KEYEVENTF_KEYUP);
}

/// Types characters that no key has.
fn type_text(text: &str) {
    for unit in text.encode_utf16() {
        key(0, unit, KEYEVENTF_UNICODE);
        key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
    }
}

/// A line of the probe that says that the content has this size in pixels.
fn sized(width: i32, height: i32) -> String {
    format!("width: {width}, height: {height}")
}

#[test]
fn pictures_are_exact_and_waiting_costs_nothing() {
    let _alone = alone();
    let mut d = Desktop::start(&[]);
    assert_eq!(d.size(), (d.px(480.0), d.px(320.0)));
    d.shows_probe(None);
    std::thread::sleep(Duration::from_secs(1));
    let before = d.used();
    std::thread::sleep(Duration::from_secs(5));
    let used = d.used() - before;
    assert!(
        used < 20.0,
        "it worked for {used} ms while nothing happened"
    );
    for (width, height) in [(640, 400), (300, 200), (301, 201)] {
        d.place(Some((width, height)));
        d.probe.wait_for(&["Resized", &sized(width, height)]);
        d.shows_probe(None);
    }
    let frames = d
        .probe
        .lines()
        .iter()
        .filter(|l| l.starts_with("frame"))
        .count();
    assert!(frames <= 5, "{frames} frames for four sizes");
    // Something that covered it goes away.
    let mut second = Probe::start(
        Command::new(probe_path(".exe")),
        &[("PROBE_SIZE", "200x100")],
    );
    second.wait_for(&["frame 1"]);
    until("it is there", || !windows(second.child.id()).is_empty());
    let other = windows(second.child.id())[0];
    // SAFETY: the window exists.
    unsafe { SetWindowPos(other, HWND_TOPMOST, LEFT + 20, TOP + 20, 0, 0, SWP_NOSIZE) };
    std::thread::sleep(Duration::from_millis(200));
    assert_ne!(
        screenshot(LEFT + 100, TOP + 100, 1, 1).at(0, 0),
        color(100, 100, 301, 201)
    );
    drop(second);
    d.shows_probe(None);
}

#[test]
fn windows_change_their_state() {
    let _alone = alone();
    let mut d = Desktop::start(&[]);
    let normal = d.size();
    d.probe.forget();
    with(VK_CONTROL, VK_M);
    d.probe.wait_for(&["State", "maximized: true"]);
    // SAFETY: the window exists.
    assert_ne!(unsafe { IsZoomed(d.window) }, 0);
    with(VK_CONTROL, VK_M);
    d.probe.wait_for(&["State", "maximized: false"]);
    until("the old size", || d.size() == normal);
    with(VK_CONTROL, VK_F);
    d.probe.wait_for(&["State", "fullscreen: true"]);
    // SAFETY: no pointers.
    let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    until("the whole screen", || d.size() == screen);
    // As below: the pointer is over the window now.
    std::thread::sleep(Duration::from_millis(300));
    with(VK_CONTROL, VK_F);
    d.probe.wait_for(&["State", "fullscreen: false"]);
    until("the old size", || d.size() == normal);
    d.shows_probe(None);
    with(VK_CONTROL, VK_R);
    until("the size asked for", || {
        d.size() == (d.px(300.0), d.px(200.0))
    });
    // Not smaller than it wants.
    d.place(Some((10, 10)));
    until("the smallest size", || {
        d.size().1 == d.px(80.0) && d.size().0 >= d.px(120.0)
    });
    with(VK_CONTROL, VK_T);
    until("the new title", || {
        let mut title = [0u16; 64];
        // SAFETY: as much room as is said.
        let len = unsafe { GetWindowTextW(d.window, title.as_mut_ptr(), 64) };
        String::from_utf16_lossy(&title[..len as usize]) == "Probe with another title"
    });
    with(VK_CONTROL, VK_H);
    d.probe.wait_for(&["State", "hidden: true"]);
    // SAFETY: the window exists.
    unsafe { ShowWindow(d.window, SW_RESTORE) };
    d.probe.wait_for(&["State", "hidden: false"]);
    // SAFETY: the window exists.
    unsafe { PostMessageW(d.window, WM_CLOSE, 0, 0) };
    d.probe.wait_for(&["CloseRequested"]);
    d.probe.finish();
}

#[test]
fn mouse_buttons_and_wheels() {
    let _alone = alone();
    let mut d = Desktop::start(&[]);
    let (x, y) = (d.px(50.0), d.px(60.0));
    move_to(LEFT + x, TOP + y);
    let at = format!(
        "position: Point {{ x: {:?}, y: {:?} }}",
        x as f32 / d.scale,
        y as f32 / d.scale
    );
    d.probe
        .wait_for(&["Pointer", "phase: Move", &at, "buttons: Buttons(0)"]);
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    d.probe.wait_for(&[
        "phase: Down",
        &at,
        "button: Some(Primary), buttons: Buttons(1)",
    ]);
    until("a red dot at the pointer", || {
        let image = screenshot(LEFT + x - 16, TOP + y - 16, 32, 32);
        image.rgb.iter().filter(|&&p| p == [255, 0, 0]).count() > 50
    });
    d.shows_probe(Some((x as usize, y as usize)));
    move_to(LEFT - 80, TOP - 70);
    d.probe
        .wait_for(&["phase: Move", "Point { x: -", "y: -", "buttons: Buttons(1)"]);
    mouse(MOUSEEVENTF_LEFTUP, 0);
    d.probe
        .wait_for(&["phase: Up", "button: Some(Primary), buttons: Buttons(0)"]);
    d.probe.wait_for(&["phase: Leave"]);
    move_to(LEFT + x, TOP + y);
    d.probe
        .wait_for(&["phase: Move", &at, "buttons: Buttons(0)"]);
    // When the pointer moves, Wine asks the X server which keys are held, and that knows nothing of these.
    std::thread::sleep(Duration::from_millis(200));
    key(VK_SHIFT, 0, 0);
    mouse(MOUSEEVENTF_RIGHTDOWN, 0);
    mouse(MOUSEEVENTF_RIGHTUP, 0);
    key(VK_SHIFT, 0, KEYEVENTF_KEYUP);
    d.probe
        .wait_for(&["phase: Down", "Some(Secondary)", "shift: true"]);
    mouse(MOUSEEVENTF_WHEEL, -120);
    d.probe.wait_for(&[
        "Wheel",
        "delta: Point { x: 0.0, y: 3.0 }, unit: Lines, phase: Single",
        &at,
    ]);
    mouse(MOUSEEVENTF_WHEEL, 60);
    d.probe
        .wait_for(&["Wheel", "delta: Point { x: 0.0, y: -1.5 }"]);
    mouse(MOUSEEVENTF_HWHEEL, 120);
    d.probe
        .wait_for(&["Wheel", "delta: Point { x: 3.0, y: 0.0 }"]);
    mouse(MOUSEEVENTF_XDOWN, XBUTTON1.into());
    mouse(MOUSEEVENTF_XUP, XBUTTON1.into());
    d.probe.wait_for(&["phase: Down", "Some(Back)"]);
    d.probe.wait_for(&["phase: Up", "Some(Back)"]);
}

#[test]
fn keys_and_text() {
    let _alone = alone();
    let mut d = Desktop::start(&[("PROBE_TEXT", "1")]);
    d.probe.forget();
    press(VK_A);
    d.probe
        .wait_for(&[r#"pressed: true, named: Character, character: "a", base: "a", text: "a", physical: KeyA, repeat: false"#]);
    d.probe.wait_for(&["pressed: false", "physical: KeyA"]);
    with(VK_SHIFT, VK_A);
    d.probe.wait_for(&["Modifiers", "shift: true"]);
    d.probe.wait_for(&["named: Shift"]);
    d.probe.wait_for(&[
        r#"character: "A", base: "a", text: "A", physical: KeyA"#,
        "shift: true",
    ]);
    // What no key types comes as text, also in two halves.
    type_text("é😀");
    d.probe.wait_for(&["Commit", "\"é\""]);
    d.probe.wait_for(&["Commit", "\"😀\""]);
    d.probe.wait_for(&["text \"aAé😀\""]);
    with(VK_CONTROL, VK_C);
    let line = d.probe.wait_for(&["pressed: true", "physical: KeyC"]);
    assert!(
        line.contains(r#"character: "c", base: "c", text: "", "#)
            && line.contains("shortcut: true"),
        "{line}"
    );
    for k in [VK_RETURN, VK_LEFT, VK_F5, VK_F10, VK_BACK] {
        press(k);
    }
    for name in ["Enter", "Left", "F5", "F10", "Backspace"] {
        d.probe
            .wait_for(&["pressed: true", &format!("named: {name},")]);
    }
    // As the driver does it while a key is held.
    (0..5).for_each(|_| key(VK_B, 0, 0));
    key(VK_B, 0, KEYEVENTF_KEYUP);
    d.probe
        .wait_for(&["pressed: true", "physical: KeyB, repeat: false"]);
    for _ in 0..4 {
        d.probe.wait_for(&[
            "pressed: true",
            r#"text: "b""#,
            "physical: KeyB, repeat: true",
        ]);
    }
    d.probe
        .wait_for(&["pressed: false", "physical: KeyB, repeat: false"]);
    // Alt alone must not start waiting for a menu.
    press(VK_MENU);
    press(VK_D);
    d.probe.wait_for(&["pressed: true", r#"text: "d""#]);
    // The old text fields get no text when there is no field.
    with(VK_CONTROL, VK_I);
    d.probe.wait_for(&["pressed: true", "physical: KeyI"]);
    d.probe.forget();
    type_text("ü");
    d.probe
        .wait_for(&["Key", r#"character: "ü", base: "ü", text: "ü""#]);
}

/// Types Japanese with the input method of Windows, if the user has it: `Add-WindowsCapability -Online -Name Language.Basic~~~ja-JP~0.0.1.0`.
#[test]
fn an_input_method_composes() {
    const JAPANESE: usize = 0x11;
    let _alone = alone();
    let mut layouts = [null_mut(); 32];
    // SAFETY: as much room as is said.
    let count = unsafe { GetKeyboardLayoutList(32, layouts.as_mut_ptr()) };
    let japanese = |l: &&HKL| **l as usize & 0x3ff == JAPANESE;
    let Some(&layout) = layouts[..count as usize].iter().find(japanese) else {
        left_out("there is no input method for Japanese");
        return;
    };
    let mut d = Desktop::start(&[("PROBE_TEXT", "1")]);
    // SAFETY: the window exists.
    unsafe { PostMessageW(d.window, WM_INPUTLANGCHANGEREQUEST, 0, layout as LPARAM) };
    // The input method is another program, and has to start.
    std::thread::sleep(Duration::from_secs(5));
    press(VK_IME_ON);
    std::thread::sleep(Duration::from_secs(1));
    d.probe.forget();
    for k in [VK_N, VK_I, VK_H, VK_O, VK_N, VK_N] {
        press(k);
        std::thread::sleep(Duration::from_millis(100));
    }
    if d.probe
        .wait(&["Preedit", "にほん"], Duration::from_secs(10))
        .is_none()
    {
        screen("nothing");
        panic!("no composition: {:#?}", d.probe.lines());
    }
    // Twice, so that it shows what else there is.
    press(VK_SPACE);
    d.probe.wait_for(&["Preedit", "日本"]);
    press(VK_SPACE);
    std::thread::sleep(Duration::from_secs(1));
    screen("candidates");
    press(VK_RETURN);
    let line = d.probe.wait_for(&["Commit"]);
    let text = line.split('"').nth(1).unwrap().to_owned();
    assert!(!text.is_empty(), "{line}");
    d.probe.wait_for(&[&format!("text \"{text}\"")]);
    // The keys belonged to it: no letter came as text, and the return key didn't, either.
    let lines = d.probe.lines();
    let keys = lines
        .iter()
        .filter(|l| l.contains("Key(") && l.contains("pressed: true"));
    let leaked: Vec<_> = keys
        .filter(|l| !l.contains("text: \"\"") || l.contains("named: Enter"))
        .collect();
    assert!(leaked.is_empty(), "{leaked:#?}");
}

fn paste() -> Option<String> {
    // SAFETY: the clipboard is open while its memory is read, and the text ends with zero.
    unsafe {
        until("the clipboard is free", || OpenClipboard(null_mut()) != 0);
        let memory = GetClipboardData(CF_UNICODETEXT);
        let text = (!memory.is_null()).then(|| {
            let p = GlobalLock(memory).cast::<u16>();
            let len = (0..).take_while(|&i| *p.add(i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            GlobalUnlock(memory);
            text
        });
        CloseClipboard();
        text
    }
}

fn copy(text: &str) {
    let text = wide(text);
    // SAFETY: the memory is as large as the text, and the clipboard takes it.
    unsafe {
        until("the clipboard is free", || OpenClipboard(null_mut()) != 0);
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
        GlobalLock(memory)
            .cast::<u16>()
            .copy_from_nonoverlapping(text.as_ptr(), text.len());
        GlobalUnlock(memory);
        assert!(!SetClipboardData(CF_UNICODETEXT, memory).is_null());
        CloseClipboard();
    }
}

#[test]
fn the_clipboard_goes_both_ways() {
    let _alone = alone();
    let mut d = Desktop::start(&[("PROBE_TEXT", "1"), ("PROBE_COPY", "two\nlines")]);
    until("the copy", || paste().as_deref() == Some("two\r\nlines"));
    let long = "Größe 1234\r\n".repeat(60_000);
    copy(&long);
    with(VK_CONTROL, VK_V);
    let line = d.probe.wait_for(&["Clipboard"]);
    let wanted = format!("{:?}", long.replace("\r\n", "\n"));
    assert!(
        line.contains(&wanted),
        "{} bytes of {}",
        line.len(),
        wanted.len()
    );
    press(VK_X);
    with(VK_CONTROL, VK_C);
    until("another copy", || paste().as_deref() == Some("copied x"));
}

/// What another program sees on the clipboard: the names of its formats, or their numbers, and what is in them.
struct Board;

impl Board {
    fn open() -> Self {
        // SAFETY: no pointers.
        until("the clipboard is free", || unsafe {
            OpenClipboard(null_mut()) != 0
        });
        Self
    }

    fn formats(&self) -> Vec<String> {
        let name = |format: u32| {
            let mut name = [0; 256];
            // SAFETY: the room is as large as is said.
            let len = unsafe { GetClipboardFormatNameW(format, name.as_mut_ptr(), 256) };
            match len {
                0 => format.to_string(),
                len => String::from_utf16(&name[..len as usize]).unwrap(),
            }
        };
        // SAFETY: it is open.
        let next = |&f: &u32| Some(unsafe { EnumClipboardFormats(f) }).filter(|&f| f != 0);
        std::iter::successors(next(&0), next).map(name).collect()
    }

    fn get(&self, format: &str) -> Option<Vec<u8>> {
        // SAFETY: it is open, and the memory as large as the system says.
        unsafe {
            let memory = GetClipboardData(number(format));
            (!memory.is_null()).then(|| {
                let start = GlobalLock(memory).cast::<u8>();
                let bytes = std::slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
                GlobalUnlock(memory);
                bytes
            })
        }
    }

    fn put(&self, format: &str, bytes: &[u8]) {
        // SAFETY: the memory is as large as the bytes, and the clipboard takes it.
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            let to = GlobalLock(memory).cast::<u8>();
            to.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            GlobalUnlock(memory);
            assert!(!SetClipboardData(number(format), memory).is_null());
        }
    }
}

impl Drop for Board {
    fn drop(&mut self) {
        // SAFETY: it is open.
        unsafe { CloseClipboard() };
    }
}

fn number(format: &str) -> u32 {
    let name = wide(format);
    // SAFETY: a string that ends with zero.
    let number = || unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    format.parse().unwrap_or_else(|_| number())
}

/// Copies these.
fn copy_as(contents: &[(&str, &[u8])]) {
    let board = Board::open();
    // SAFETY: it is open.
    unsafe { EmptyClipboard() };
    for (format, bytes) in contents {
        board.put(format, bytes);
    }
}

/// The number that the probe says for these bytes.
fn sum(bytes: &[u8]) -> String {
    let add = |sum: u32, &b: &u8| sum.wrapping_mul(31).wrapping_add(b as i8 as u32);
    let sum = bytes.iter().fold(1, add);
    format!("content {} bytes, sum {sum}", bytes.len())
}

const CF_HDROP: &str = "15";
const CF_DIBV5: &str = "17";

#[test]
fn many_forms_go_both_ways() {
    let _alone = alone();
    let mut d = Desktop::start(&[("PROBE_TOLD", "1")]);
    d.probe.tell("offer html=<b>Größe</b> 语|later:700:png=64x48|text=Größe 语|files=C:\\a b;D:\\c|application/x-own=1\\02");
    d.probe.wait_for(&["done offer"]);
    until("it is there", || {
        Board::open()
            .formats()
            .iter()
            .any(|f| f == "application/x-own")
    });
    let board = Board::open();
    let formats = board.formats();
    let own = [
        "HTML Format",
        "PNG",
        CF_DIBV5,
        "13",
        CF_HDROP,
        "application/x-own",
    ];
    assert_eq!(formats[..6], own);
    let html = String::from_utf8(board.get("HTML Format").unwrap()).unwrap();
    assert!(
        html.contains("<!--StartFragment--><b>Größe</b> 语<!--EndFragment-->"),
        "{html}"
    );
    assert_eq!(board.get("application/x-own").unwrap()[..3], *b"1\x002");
    let files = board.get(CF_HDROP).unwrap();
    let names = wide("C:\\a b\0D:\\c\0");
    let names: Vec<u8> = names.into_iter().flat_map(u16::to_le_bytes).collect();
    assert_eq!(files[20..][..names.len()], names);
    // Nobody wanted the picture yet, so nobody has made it.
    let lines = d.probe.lines().join("\n");
    assert!(!lines.contains("makes"), "{lines}");
    // The window goes on while it is made.
    let start = std::time::Instant::now();
    let png = std::thread::scope(|s| {
        let paste = s.spawn(|| {
            // The clipboard belongs to the thread that has opened it.
            let board = Board::open();
            (board.get("PNG").unwrap(), board.get(CF_DIBV5).unwrap())
        });
        drop(board);
        d.probe.wait_for(&["makes png on another thread"]);
        d.probe.tell("title still there");
        d.probe.wait_for(&["done title"]);
        assert!(start.elapsed() < Duration::from_millis(600));
        let (png, dib) = paste.join().unwrap();
        assert_eq!(dib.len(), 124 + 64 * 48 * 4);
        png
    });
    assert!(png.starts_with(b"\x89PNG") && png.ends_with(b"IEND\xae\x42\x60\x82"));
    // What we have copied ourselves.
    for (form, content) in [
        ("html", r#"Some(Html("<b>Größe</b> 语"))"#),
        ("text", r#"Some(Text("Größe 语"))"#),
        ("files", r#"Some(Files(["C:\\a b", "D:\\c"]))"#),
        ("application/x-own", &sum(b"1\x002")),
        ("png", &sum(&png)),
        ("image/jpeg", "None"),
    ] {
        d.probe.tell(&format!("read {form}"));
        d.probe.wait_for(&["ontent", content]);
    }
    // Text alone goes the same way from now on.
    d.probe.tell("copy alone");
    until("the text", || paste().as_deref() == Some("alone"));
    assert_eq!(Board::open().formats()[0], "13");

    // What others have copied.
    let dib = |bytes: &[u8]| {
        let mut dib = vec![40, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 32, 0];
        dib.resize(40, 0);
        dib.extend_from_slice(bytes);
        dib
    };
    for (contents, answers) in [
        (
            vec![
                ("HTML Format", &b"<i>\xc3\xa4</i>"[..]),
                ("image/bmp", b"BM\0"),
                (CF_HDROP, &files),
            ],
            [
                ("forms", r#"[Html, Other("image/bmp"), Files]"#),
                ("read html", r#"Html("<i>ä</i>")"#),
                ("read files", r#"Files(["C:\\a b", "D:\\c"])"#),
                ("read image/bmp", &sum(b"BM\0")),
                ("read png", "None"),
            ],
        ),
        // Not what its name says, and files that would be somewhere else in the memory.
        (
            vec![
                ("PNG", b"nonsense"),
                (CF_HDROP, &[0xff; 24]),
                ("8", &[1; 64]),
            ],
            [
                ("forms", "[Png, Files]"),
                ("read png", "None"),
                ("read files", "Files([])"),
                ("read html", "None"),
                ("read text", "None"),
            ],
        ),
    ] {
        copy_as(&contents);
        for (what, answer) in answers {
            d.probe.tell(what);
            let notice = if what == "forms" { "Forms" } else { "ontent" };
            d.probe.wait_for(&[notice, answer]);
        }
    }
    copy_as(&[("PNG", &png)]);
    d.probe.tell("read png");
    d.probe.wait_for(&[&sum(&png)]);
    copy_as(&[("8", &dib(&[1, 2, 3, 0]))]);
    d.probe.tell("read png");
    d.probe.wait_for(&["ClipboardContent", "Some(Png("]);

    // What was still to be made when the program ended.
    d.probe.tell("offer later:1200:png=64x48");
    d.probe.wait_for(&["done offer"]);
    d.probe.tell("q");
    d.probe.finish();
    assert_eq!(Board::open().get("PNG").as_ref(), Some(&png));
}

/// The parts of the system for programs in .NET on the other side.
#[test]
fn many_forms_go_to_dot_net_and_back() {
    let _alone = alone();
    if in_wine() {
        left_out("Wine has no .NET");
        return;
    }
    let run = |script: &str| {
        let all = format!(
            "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.Windows.Forms, System.Drawing; \
             $c = [System.Windows.Forms.Clipboard]; {script}"
        );
        let mut command = Command::new("powershell");
        let out = command
            .args(["-NoProfile", "-STA", "-Command", &all])
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{error}");
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .replace("\r\n", "\n")
    };
    let mut d = Desktop::start(&[("PROBE_TOLD", "1")]);
    d.probe
        .tell("offer html=<b>bold</b>|later:100:png=64x48|text=plain|files=C:\\a b;D:\\c");
    d.probe.wait_for(&["done offer"]);
    let seen = run(
        "$c::GetText(); $c::GetFileDropList(); $i = $c::GetImage(); \"$($i.Width) $($i.Height)\"; \
         $c::GetText('Html') -match '<!--StartFragment--><b>bold</b><!--EndFragment-->'",
    );
    assert_eq!(seen, "plain\nC:\\a b\nD:\\c\n64 48\nTrue");
    run(
        "$f = New-Object System.Collections.Specialized.StringCollection; [void]$f.Add('C:\\x y'); \
         $c::SetFileDropList($f)",
    );
    d.probe.tell("read files");
    d.probe.wait_for(&[r#"Files(["C:\\x y"])"#]);
    run("$b = New-Object System.Drawing.Bitmap 7, 5; $b.SetPixel(0, 0, 'Red'); $c::SetImage($b)");
    d.probe.tell("forms");
    d.probe.wait_for(&["ClipboardForms", "Png"]);
    let file = std::env::temp_dir().join("mosaic-clipboard.png");
    d.probe.tell(&format!("keep {}", file.display()));
    d.probe.tell("read png");
    d.probe.wait_for(&["ClipboardContent", "Some(Png("]);
    d.probe.wait_for(&["kept"]);
    let seen = run(&format!(
        "$i = [System.Drawing.Bitmap]::FromFile('{}'); \"$($i.Width) $($i.Height) $($i.GetPixel(0, 0).Name)\"",
        file.display()
    ));
    assert_eq!(seen, "7 5 ffff0000");
    let _ = std::fs::remove_file(file);
}

/// Another program that has copied something, and doesn't give it.
#[test]
fn nobody_can_hold_the_program_up() {
    let _alone = alone();
    let mut d = Desktop::start(&[("PROBE_TOLD", "1")]);
    let (ready, is_ready) = std::sync::mpsc::channel();
    let (end, is_over) = std::sync::mpsc::channel::<()>();
    let other = std::thread::spawn(move || {
        // SAFETY: a class of the system, and strings that end with zero. The window belongs to this thread, which doesn't look for messages.
        unsafe {
            let class = wide("STATIC");
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                null_mut(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            until("the clipboard is free", || OpenClipboard(window) != 0);
            EmptyClipboard();
            SetClipboardData(CF_UNICODETEXT, null_mut());
            CloseClipboard();
        }
        ready.send(()).unwrap();
        let _ = is_over.recv();
    });
    is_ready.recv().unwrap();
    let start = std::time::Instant::now();
    d.probe.tell("forms");
    d.probe.wait_for(&["ClipboardForms", "[Text]"]);
    d.probe.tell("read text");
    d.probe.wait_for(&["done read"]);
    d.probe.tell("title still there");
    d.probe.wait_for(&["done title"]);
    assert!(start.elapsed() < Duration::from_secs(3));
    let answer = |d: &Desktop| {
        d.probe
            .lines()
            .iter()
            .any(|l| l.contains("ClipboardContent"))
    };
    while !answer(&d) && start.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(100));
    }
    println!("the answer has come after {:?}", start.elapsed());
    assert!(answer(&d));
    drop(end);
    other.join().unwrap();
}

#[test]
fn two_windows_and_animation() {
    let _alone = alone();
    let mut d = Desktop::start(&[
        ("PROBE_WINDOWS", "2"),
        ("PROBE_ANIMATE", "1"),
        ("PROBE_LOG_FRAMES", "1"),
    ]);
    d.probe.wait_for(&["frame 2 "]);
    std::thread::sleep(Duration::from_millis(1500));
    let lines = d.probe.lines();
    for window in ["frame 1 ", "frame 2 "] {
        let mine = || lines.iter().filter(|l| l.starts_with(window));
        let times: Vec<f64> = mine()
            .map(|l| l.split("time=").nth(1).unwrap().parse().unwrap())
            .collect();
        let mut steps: Vec<f64> = times.windows(2).map(|t| t[1] - t[0]).collect();
        steps.sort_by(f64::total_cmp);
        // Displays have 60 to 500 pictures per second.
        let step = steps[steps.len() / 2];
        assert!((1.9..40.0).contains(&step), "a frame every {step} ms");
        assert!(times.windows(2).all(|t| t[1] > t[0]), "{times:?}");
        assert!(!mine().next_back().unwrap().contains("age=0"));
    }
    assert_eq!(windows(d.probe.child.id()).len(), 2);
    with(VK_CONTROL, VK_W);
    d.probe.wait_for(&["closed"]);
    until("one is left", || windows(d.probe.child.id()).len() == 1);
}

#[test]
fn the_user_moves_the_window_while_it_draws() {
    let _alone = alone();
    let mut d = Desktop::start(&[("PROBE_ANIMATE", "1"), ("PROBE_LOG_FRAMES", "1")]);
    // Hold the title bar.
    move_to(LEFT + d.px(100.0), TOP - d.px(12.0));
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    for step in 1..10 {
        move_to(LEFT + d.px(100.0) + step * 5, TOP - d.px(12.0) + step * 3);
        std::thread::sleep(Duration::from_millis(20));
    }
    d.probe.forget();
    for _ in 0..10 {
        d.probe.wait_for(&["frame 1"]);
    }
    mouse(MOUSEEVENTF_LEFTUP, 0);
    let wanted = format!("Moved(Point {{ x: {:?}", (LEFT + 45) as f32 / d.scale);
    d.probe.read = 0;
    // Wine leaves this to the window manager, which may ignore a pointer that isn't moved by hand.
    if d.probe.wait(&[&wanted], Duration::from_secs(5)).is_none() {
        assert!(in_wine(), "it didn't move");
        left_out("windows can't be dragged here");
    }
}

/// Windows show their content while they are dragged. The setting of before comes back with the end.
struct FullDrag(i32);

impl FullDrag {
    fn set(on: i32) {
        // SAFETY: no pointers.
        unsafe { SystemParametersInfoW(SPI_SETDRAGFULLWINDOWS, on as u32, null_mut(), 0) };
    }

    fn new() -> Self {
        let mut before = 0;
        // SAFETY: valid for writing.
        unsafe {
            SystemParametersInfoW(SPI_GETDRAGFULLWINDOWS, 0, (&raw mut before).cast(), 0);
        }
        Self::set(1);
        Self(before)
    }
}

impl Drop for FullDrag {
    fn drop(&mut self) {
        Self::set(self.0);
    }
}

/// Resizes it by its corner, and looks at each size on the way: an old picture in a new frame would be seen.
#[test]
fn the_user_resizes_the_window() {
    let _alone = alone();
    // Servers only show an outline until the button is let go.
    let _full = FullDrag::new();
    let mut d = Desktop::start(&[]);
    let (width, height) = d.size();
    // The edge that can be held is just outside of the content.
    let at = |dx: i32, dy: i32| move_to(LEFT + width + dx + 2, TOP + height + dy + 2);
    at(0, 0);
    std::thread::sleep(Duration::from_millis(100));
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    for step in 1..=5 {
        for part in 1..=8 {
            at((step - 1) * 16 + part * 2, (step - 1) * 8 + part);
            std::thread::sleep(Duration::from_millis(10));
        }
        let wanted = sized(width + step * 16, height + step * 8);
        if d.probe
            .wait(&["Resized", &wanted], Duration::from_secs(5))
            .is_none()
        {
            mouse(MOUSEEVENTF_LEFTUP, 0);
            assert!(in_wine(), "it isn't {wanted}");
            left_out("windows can't be resized by hand here");
            return;
        }
        let (x, y) = ((width + step * 16) as usize, (height + step * 8) as usize);
        d.shows_probe(Some((x, y)));
    }
    mouse(MOUSEEVENTF_LEFTUP, 0);
    // The user is done, and the window still works.
    press(VK_A);
    d.probe.wait_for(&["Key", r#"character: "a""#]);
}

/// A finger, or a pen: a device that doesn't exist, which Windows takes for a real one.
struct Contact(HSYNTHETICPOINTERDEVICE, i32);

impl Contact {
    fn new(kind: i32) -> Option<Self> {
        // SAFETY: no pointers.
        let device = unsafe { CreateSyntheticPointerDevice(kind, 1, POINTER_FEEDBACK_NONE) };
        (!device.is_null()).then_some(Self(device, kind))
    }

    /// Touches, or doesn't, at this place in the content.
    fn at(&self, x: i32, y: i32, flags: u32) {
        let place = POINT {
            x: LEFT + x,
            y: TOP + y,
        };
        // SAFETY: the structures are only numbers and handles.
        unsafe {
            let mut info: POINTER_TYPE_INFO = std::mem::zeroed();
            info.r#type = self.1;
            let about = if self.1 == PT_PEN {
                let pen = &mut info.Anonymous.penInfo;
                pen.penMask = PEN_MASK_PRESSURE | PEN_MASK_TILT_X | PEN_MASK_TILT_Y;
                (pen.pressure, pen.tiltX, pen.tiltY) = (256, 30, -15);
                &mut pen.pointerInfo
            } else {
                let touch = &mut info.Anonymous.touchInfo;
                touch.touchMask = TOUCH_MASK_CONTACTAREA | TOUCH_MASK_PRESSURE;
                touch.pressure = 512;
                touch.rcContact = RECT {
                    left: place.x - 2,
                    top: place.y - 2,
                    right: place.x + 2,
                    bottom: place.y + 2,
                };
                &mut touch.pointerInfo
            };
            about.pointerType = self.1;
            about.ptPixelLocation = place;
            about.pointerFlags = flags;
            let done = InjectSyntheticPointerInput(self.0, &raw const info, 1);
            assert_ne!(done, 0, "{}", std::io::Error::last_os_error());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl Drop for Contact {
    fn drop(&mut self) {
        // SAFETY: it exists.
        unsafe { DestroySyntheticPointerDevice(self.0) };
    }
}

#[test]
fn fingers_and_pens() {
    const HOVER: u32 = POINTER_FLAG_INRANGE | POINTER_FLAG_UPDATE;
    const DOWN: u32 = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT | POINTER_FLAG_DOWN;
    const MOVE: u32 = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT | POINTER_FLAG_UPDATE;
    let _alone = alone();
    let mut d = Desktop::start(&[]);
    // Wine has the functions, but does nothing in them.
    if in_wine() {
        left_out("Wine has no devices that don't exist");
        return;
    }
    // Not exactly there, because devices have units of their own.
    let near = |line: &str, x: i32, y: i32| {
        let place = line.split("position: Point { x: ").nth(1).unwrap();
        let (is_x, rest) = place.split_once(", y: ").unwrap();
        let is_y = rest.split_once(' ').unwrap().0;
        for (is, wanted) in [(is_x, x), (is_y, y)] {
            let off = is.parse::<f32>().unwrap() - wanted as f32 / d.scale;
            assert!(off.abs() < 0.1, "{line}");
        }
    };
    let (start, end) = ((60, 80), (160, 130));
    let finger = Contact::new(PT_TOUCH).expect("a finger");
    finger.at(60, 80, DOWN);
    for step in 1..=10 {
        finger.at(60 + step * 10, 80 + step * 5, MOVE);
    }
    finger.at(160, 130, POINTER_FLAG_UP);
    let line = d.probe.wait_for(&["kind: Touch, id: 1", "phase: Down"]);
    near(&line, start.0, start.1);
    let mut last = String::new();
    for _ in 1..=10 {
        last = d.probe.wait_for(&["kind: Touch, id: 1", "phase: Move"]);
    }
    near(&last, end.0, end.1);
    let line = d.probe.wait_for(&["kind: Touch, id: 1", "phase: Up"]);
    near(&line, end.0, end.1);
    // It isn't a mouse as well.
    std::thread::sleep(Duration::from_millis(500));
    let lines = d.probe.lines();
    let mouse = lines
        .iter()
        .find(|l| l.contains("kind: Mouse") && l.contains("phase: Down"));
    assert_eq!(mouse, None);
    drop(finger);

    d.probe.forget();
    let pen = Contact::new(PT_PEN).expect("a pen");
    pen.at(60, 80, HOVER);
    pen.at(60, 80, DOWN);
    pen.at(160, 130, MOVE);
    pen.at(160, 130, POINTER_FLAG_INRANGE | POINTER_FLAG_UP);
    let line = d
        .probe
        .wait_for(&["kind: Pen", "phase: Move", "pressure: 0.0"]);
    near(&line, start.0, start.1);
    let line = d.probe.wait_for(&["kind: Pen", "phase: Down"]);
    near(&line, start.0, start.1);
    assert!(
        line.contains("pressure: 0.25") && line.contains("tilt: (30.0, -15.0)"),
        "{line}"
    );
    let line = d
        .probe
        .wait_for(&["kind: Pen", "phase: Move", "pressure: 0.25"]);
    near(&line, end.0, end.1);
    let line = d.probe.wait_for(&["kind: Pen", "phase: Up"]);
    near(&line, end.0, end.1);
}

/// Keeps a picture of all of the screen.
fn screen(name: &str) {
    // SAFETY: a plain query.
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    screenshot(0, 0, width, height).keep(name);
}

#[test]
fn files_are_chosen_in_dialogs() {
    let _alone = alone();
    let mut d = Desktop::start(&[]);
    let folder = Folder::new("dialog");
    let files = ["zwei.png", "übung.png"].map(|name| folder.join(name));
    for file in &files {
        std::fs::write(file, "").unwrap();
    }
    let dialog = |d: &Desktop| {
        let find = || {
            windows(d.probe.child.id())
                .into_iter()
                .find(|&w| w != d.window)
        };
        until("the dialog", || find().is_some());
        // SAFETY: the window exists.
        unsafe { SetForegroundWindow(find().unwrap()) };
        std::thread::sleep(Duration::from_millis(500));
    };
    // The files that the probe says were chosen. Dialogs answer with long names, and the folder for temporary files often has a short one.
    let chosen = |line: &str| -> Vec<PathBuf> {
        let list = line.split_once(", [").unwrap().1;
        let names = list.split('"').skip(1).step_by(2);
        names
            .map(|n| std::fs::canonicalize(n.replace("\\\\", "\\")).unwrap())
            .collect()
    };
    let there = files.each_ref().map(|f| std::fs::canonicalize(f).unwrap());
    // Several names only go together in the folder that is shown.
    let one = vec![files[0].display().to_string()];
    let two = vec![
        files[0].parent().unwrap().display().to_string(),
        "\"zwei.png\" \"übung.png\"".to_owned(),
    ];
    for (typed, count) in [(one, 1), (two, 2)] {
        d.probe.forget();
        with(VK_CONTROL, VK_O);
        dialog(&d);
        for text in &typed {
            with(VK_CONTROL, VK_A);
            type_text(text);
            press(VK_RETURN);
            std::thread::sleep(Duration::from_millis(500));
        }
        let Some(line) = d.probe.wait(&["notice Dialog"], Duration::from_secs(10)) else {
            screen("waits");
            panic!("{typed:?} wasn't chosen");
        };
        let mut chosen = chosen(&line);
        chosen.sort_by_key(|file| there.iter().position(|t| t == file));
        assert_eq!(chosen, there[..count], "{line}");
        d.front();
    }
    with(VK_CONTROL, VK_S);
    dialog(&d);
    press(VK_ESCAPE);
    let line = d.probe.wait_for(&["notice Dialog"]);
    assert!(line.contains("[]"), "{line}");
    // The window works again.
    d.front();
    press(VK_A);
    d.probe.wait_for(&["Key", r#"character: "a""#]);
}

#[test]
fn unusual_windows() {
    let _alone = alone();
    // Without a frame: the content is all of it.
    let d = Desktop::start(&[("PROBE_BARE", "1")]);
    // SAFETY: the window exists, and the rectangle is valid.
    let outer = unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(d.window, &raw mut r);
        (r.right - r.left, r.bottom - r.top)
    };
    assert_eq!(
        (outer, d.size()),
        ((d.px(480.0), d.px(320.0)), (d.px(480.0), d.px(320.0)))
    );
    d.shows_probe(None);
    drop(d);
    // Half transparent, over another one.
    let behind = Desktop::start(&[("PROBE_SIZE", "400x300")]);
    behind.shows_probe(None);
    let clear = Desktop::start(&[
        ("PROBE_BARE", "1"),
        ("PROBE_CLEAR", "1"),
        ("PROBE_SIZE", "200x100"),
    ]);
    let (width, height) = clear.size();
    let (x, y) = (width / 2, height / 2);
    let mix = {
        let (front, back) = (
            color(x as usize, y as usize, width as usize, height as usize),
            behind.size(),
        );
        let back = color(x as usize, y as usize, back.0 as usize, back.1 as usize);
        [0, 1, 2].map(|i| ((u32::from(front[i]) * 128 + u32::from(back[i]) * 127) / 255) as u8)
    };
    let mut last = [0; 3];
    let mut tries = 0;
    until("both windows are seen", || {
        last = screenshot(LEFT + x, TOP + y, 1, 1).at(0, 0);
        tries += 1;
        (in_wine() && tries > 100) || last.iter().zip(mix).all(|(a, b)| a.abs_diff(b) <= 3)
    });
    if tries > 100 {
        left_out(format_args!(
            "this X server shows no transparency, {last:?} instead of {mix:?}"
        ));
    }
}

/// The settings of the display, which the user changes while programs run. Those of before come back with the end.
struct DisplaySettings;

impl DisplaySettings {
    fn resolution(width: u32, height: u32) -> bool {
        // SAFETY: a valid structure, which says which parts of it are filled in.
        unsafe {
            let mut mode: DEVMODEW = std::mem::zeroed();
            mode.dmSize = size_of::<DEVMODEW>() as u16;
            (mode.dmPelsWidth, mode.dmPelsHeight) = (width, height);
            mode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
            ChangeDisplaySettingsW(&raw const mode, CDS_FULLSCREEN) == DISP_CHANGE_SUCCESSFUL
        }
    }

    /// So many steps above the scale that is recommended. The settings use this, which has no documentation.
    fn scale(steps: u32) {
        const SPI_SETLOGICALDPIOVERRIDE: u32 = 0x9f;
        // SAFETY: no pointers.
        unsafe { SystemParametersInfoW(SPI_SETLOGICALDPIOVERRIDE, steps, null_mut(), 1) };
    }
}

impl Drop for DisplaySettings {
    fn drop(&mut self) {
        Self::scale(0);
        // SAFETY: nothing means what is in the registry.
        unsafe { ChangeDisplaySettingsW(std::ptr::null(), 0) };
        // All windows hear of it. Until then the next one may start with what was.
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// A number among the settings of the user, which is again what it was before at the end.
struct Setting {
    key: &'static str,
    name: &'static str,
    before: Option<u32>,
}

impl Setting {
    fn new(key: &'static str, name: &'static str, value: u32) -> Self {
        let output = Command::new("reg")
            .args(["query", key, "/v", name])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let before = text.split_whitespace().find_map(|word| {
            let digits = word.strip_prefix("0x")?;
            u32::from_str_radix(digits, 16).ok()
        });
        let this = Self { key, name, before };
        this.set(value);
        this
    }

    fn set(&self, value: u32) {
        let value = value.to_string();
        let status = Command::new("reg")
            .args(["add", self.key, "/v", self.name, "/t", "REG_DWORD"])
            .args(["/d", &value, "/f"])
            .status();
        assert!(status.is_ok_and(|s| s.success()), "{} isn't set", self.name);
    }
}

impl Drop for Setting {
    fn drop(&mut self) {
        match self.before {
            Some(value) => self.set(value),
            None => {
                let _ = Command::new("reg")
                    .args(["delete", self.key, "/v", self.name, "/f"])
                    .status();
            }
        }
    }
}

#[test]
fn the_accent_and_the_size_of_text_change() {
    let _alone = alone();
    let mut d = Desktop::start(&[]);
    // The settings write this and tell all windows.
    let accent = Setting::new(
        r"HKCU\Software\Microsoft\Windows\DWM",
        "AccentColor",
        0xff_c3_b2_a1,
    );
    // SAFETY: the window exists, and there is no pointer.
    unsafe { PostMessageW(d.window, WM_DWMCOLORIZATIONCOLORCHANGED, 0, 0) };
    d.probe
        .wait_for(&["appearance", "accent: Some([161, 178, 195])"]);
    let size = Setting::new(
        r"HKCU\Software\Microsoft\Accessibility",
        "TextScaleFactor",
        150,
    );
    // SAFETY: as above. It can't be posted, because there could be a pointer.
    unsafe { SendMessageW(d.window, WM_SETTINGCHANGE, 0, 0) };
    d.probe.wait_for(&["appearance", "text_scale: 1.5"]);
    drop((accent, size));
}

#[test]
fn the_display_gets_another_scale() {
    let _alone = alone();
    if in_wine() {
        left_out("Wine has one scale");
        return;
    }
    let _settings = DisplaySettings;
    // Small ones only have 100 %.
    if !DisplaySettings::resolution(1920, 1080) {
        left_out("the display has no other resolution");
        return;
    }
    let mut d = Desktop::start(&[]);
    let first = d.scale;
    for steps in [1, 2, 0] {
        let before = d.scale;
        DisplaySettings::scale(steps);
        for _ in 0..100 {
            // SAFETY: the window exists.
            d.scale = unsafe { GetDpiForWindow(d.window) } as f32 / 96.0;
            if d.scale != before {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if d.scale == before {
            assert!(before == first, "it stays at {before}");
            left_out(format_args!("the display has no other scale than {before}"));
            return;
        }
        eprintln!("a scale of {}", d.scale);
        // Everything is as large as before for the user.
        let size = sized(d.px(480.0), d.px(320.0));
        d.probe
            .wait_for(&["Resized", &size, &format!("scale: {:?}", d.scale)]);
        std::thread::sleep(Duration::from_secs(1));
        d.place(None);
        d.shows_probe(None);
        screen(&format!("scale-{:?}", d.scale));
    }
    assert_eq!(d.scale, first);
}

#[test]
fn screen_readers_find_the_window() {
    let _alone = alone();
    if !cfg!(feature = "accessibility") {
        return;
    }
    let mut d = Desktop::start(&[]);
    const UIA_ROOT: isize = -25;
    // SAFETY: the window exists.
    let answer = unsafe { SendMessageW(d.window, WM_GETOBJECT, 0, UIA_ROOT) };
    d.probe.wait_for(&["accessibility 1"]);
    // Wine has only a part of this.
    assert!(answer != 0 || in_wine());
}

/// Reads the window as Narrator does, and presses the button: through UI Automation, from another process.
#[test]
fn narrator_sees_and_acts() {
    let _alone = alone();
    if !cfg!(feature = "accessibility") {
        return;
    }
    if in_wine() {
        left_out("Wine has no UI Automation for others");
        return;
    }
    let mut d = Desktop::start(&[]);
    let script = format!(
        r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$window = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]{})
$all = $window.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)
foreach ($e in $all) {{
    $c = $e.Current; $r = $c.BoundingRectangle
    "$($c.ControlType.ProgrammaticName) '$($c.Name)' $($r.X),$($r.Y),$($r.Width),$($r.Height)"
}}
function Named($name) {{ $all | Where-Object {{ $_.Current.Name -eq $name }} | Select-Object -First 1 }}
(Named 'Press me').GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
$check = (Named 'Check me').GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
"before $($check.Current.ToggleState)"
$check.Toggle()
Start-Sleep -Milliseconds 500
"after $($check.Current.ToggleState)"
$field = (Named 'Text').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
$field.SetValue('abc')
Start-Sleep -Milliseconds 500
"text $($field.Current.Value)"
"#,
        d.window as isize
    );
    let said = output(Command::new("powershell").args(["-NoProfile", "-Command", &script]));
    eprintln!("{said}");
    // The probe says places in pixels.
    let place = format!("{},{},100,30", LEFT + 10, TOP + 10);
    for wanted in [
        &format!("ControlType.Button 'Press me' {place}"),
        "ControlType.CheckBox 'Check me'",
        "ControlType.Edit 'Text'",
        "before Off",
        "after On",
        "text abc",
    ] {
        assert!(said.contains(wanted), "no {wanted:?}");
    }
    d.probe.wait_for(&["Accessibility", "Click", "#2"]);
}

/// The window with which a program hears of the session. Nobody sees it.
fn session_window(process: u32) -> Option<HWND> {
    let class = wide("MosaicSession");
    let (mut window, mut owner) = (null_mut(), 0);
    loop {
        // SAFETY: a class that ends with zero, and windows that come from the system.
        unsafe {
            window = FindWindowExW(null_mut(), window, class.as_ptr(), std::ptr::null());
            if window.is_null() {
                return None;
            }
            GetWindowThreadProcessId(window, &raw mut owner);
        }
        if owner == process {
            return Some(window);
        }
    }
}

/// Lets the Restart Manager end a program, as installers do. It says the same to it as the system at the end of a session. False when it couldn't.
fn end_for_an_update(process: u32) -> bool {
    #[repr(C)]
    struct Unique(u32, FILETIME);
    type Start = unsafe extern "system" fn(*mut u32, u32, *mut u16) -> u32;
    type Register = unsafe extern "system" fn(
        u32,
        u32,
        *const *const u16,
        u32,
        *const Unique,
        u32,
        *const *const u16,
    ) -> u32;
    type Shutdown =
        unsafe extern "system" fn(u32, u32, Option<unsafe extern "system" fn(u32)>) -> u32;
    type End = unsafe extern "system" fn(u32) -> u32;
    let time = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut program, mut rest) = (Unique(process, time), [time; 3]);
    let (mut session, mut key) = (0, [0u16; 64]);
    // SAFETY: the functions have these types, and get room for what they write.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        let [a, b, c] = &mut rest;
        GetProcessTimes(handle, &raw mut program.1, a, b, c);
        CloseHandle(handle);
        let library = LoadLibraryA(c"rstrtmgr.dll".as_ptr().cast());
        let find = |name: &std::ffi::CStr| GetProcAddress(library, name.as_ptr().cast()).unwrap();
        type Found = unsafe extern "system" fn() -> isize;
        let start: Start = std::mem::transmute::<Found, Start>(find(c"RmStartSession"));
        let register = std::mem::transmute::<Found, Register>(find(c"RmRegisterResources"));
        let shutdown = std::mem::transmute::<Found, Shutdown>(find(c"RmShutdown"));
        let end = std::mem::transmute::<Found, End>(find(c"RmEndSession"));
        assert_eq!(start(&raw mut session, 0, key.as_mut_ptr()), 0);
        let nothing = std::ptr::null();
        let registered = register(session, 0, nothing, 1, &raw const program, 0, nothing);
        assert_eq!(registered, 0);
        let result = shutdown(session, 0, None);
        eprintln!("the Restart Manager says {result}");
        end(session);
        result == 0
    }
}

#[test]
fn sleep_and_the_end_of_the_session() {
    let _alone = alone();
    let d = Desktop::start(&[]);
    assert_eq!(session_window(d.probe.child.id()), None, "nobody has asked");
    drop(d);
    let mut d = Desktop::start(&[("PROBE_SESSION", "300")]);
    let window = session_window(d.probe.child.id()).expect("a window for it");
    let tell = |message, w: u32| {
        let mut answer = 0;
        // SAFETY: a window, and room for the answer.
        let sent = unsafe {
            SendMessageTimeoutW(
                window,
                message,
                w as usize,
                0,
                SMTO_NORMAL,
                5000,
                &raw mut answer,
            )
        };
        assert_ne!(sent, 0, "no answer");
        answer
    };
    // The system says so to every window, and to those that ask for it.
    let before = std::time::Instant::now();
    tell(WM_POWERBROADCAST, PBT_APMSUSPEND);
    assert!(
        before.elapsed() > Duration::from_millis(300),
        "it didn't wait"
    );
    tell(WM_POWERBROADCAST, PBT_APMSUSPEND);
    d.probe.wait_for(&["notice Sleep"]);
    d.probe.wait_for(&["saved"]);
    tell(WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC);
    tell(WM_POWERBROADCAST, PBT_APMRESUMESUSPEND);
    d.probe.wait_for(&["notice Wake"]);
    // Somebody else has kept the user here.
    assert_eq!(tell(WM_QUERYENDSESSION, 0), 1);
    tell(WM_ENDSESSION, 0);
    let soon = Duration::from_millis(500);
    assert_eq!(d.probe.wait(&["notice"], soon), None);
    if in_wine() {
        tell(WM_ENDSESSION, 1);
    } else {
        assert!(end_for_an_update(d.probe.child.id()));
    }
    d.probe.wait_for(&["notice Ending"]);
    d.probe.wait_for(&["saved"]);
    d.probe.wait_for(&["end frames="]);
}

/// Where a window of the system with this name is, if it is on the screen.
fn system_window(name: &str) -> Option<RECT> {
    let (class, name) = (wide("Windows.UI.Core.CoreWindow"), wide(name));
    let mut place = RECT::default();
    // SAFETY: strings that end with zero, and room for the place.
    unsafe {
        let window = FindWindowW(class.as_ptr(), name.as_ptr());
        let there = !window.is_null()
            && IsWindowVisible(window) != 0
            && GetWindowRect(window, &raw mut place) != 0;
        there.then_some(place)
    }
}

#[test]
fn notifications_have_numbers() {
    let _alone = alone();
    if in_wine() {
        left_out("Wine has no notifications");
        return;
    }
    let mut d = Desktop::start(&[("PROBE_TOLD", "1")]);
    d.probe.tell("notify Hello|<b>bold</b> & &lt;more|Yes|No");
    let line = d.probe.wait_for(&["notice Notification(RequestId(1), "]);
    std::thread::sleep(Duration::from_secs(2));
    screen("toast");
    assert!(line.contains("Shown"), "{line}");
    d.probe.tell("renotify 1 Second|text");
    d.probe
        .wait_for(&["notice Notification(RequestId(1), Shown)"]);
    std::thread::sleep(Duration::from_secs(2));
    screen("toast-replaced");
    // The user of the machines of GitHub doesn't want to be disturbed, so there it is only in the list, below the switch for that.
    let banner = system_window("New notification");
    if banner.is_none() {
        with(VK_LWIN, VK_N);
        std::thread::sleep(Duration::from_secs(3));
        screen("toast-list");
    }
    // SAFETY: a plain query.
    let right = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let place = banner.map_or((right - 200, 265), |r| {
        ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
    });
    move_to(place.0, place.1);
    std::thread::sleep(Duration::from_millis(300));
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    mouse(MOUSEEVENTF_LEFTUP, 0);
    let clicked = ["notice Notification(RequestId(1), Clicked)"];
    if d.probe.wait(&clicked, Duration::from_secs(5)).is_none() {
        screen("toast-clicked");
        left_out(format_args!(
            "no notification was found to click at {place:?}"
        ));
    }
    press(VK_ESCAPE);
    d.probe.tell("notify Third|text");
    d.probe.wait_for(&["RequestId(2), Shown"]);
    d.probe.tell("withdraw 2");
    std::thread::sleep(Duration::from_secs(2));
    screen("toast-withdrawn");
    let soon = Duration::from_millis(500);
    assert_eq!(d.probe.wait(&["notice"], soon), None);
}

/// Entries of the registry that an installer would write.
struct Registered(Vec<String>);

impl Registered {
    fn set(&mut self, key: &str, name: Option<&str>, value: &str) {
        let key = format!(r"HKLM\Software\Classes\{key}");
        let mut command = Command::new("reg");
        command.args(["add", &key, "/f", "/t", "REG_SZ", "/d", value]);
        match name {
            Some(name) => command.args(["/v", name]),
            None => command.arg("/ve"),
        };
        output(&mut command);
        self.0.push(key);
    }
}

impl Drop for Registered {
    fn drop(&mut self) {
        for key in &self.0 {
            let _ = Command::new("reg").args(["delete", key, "/f"]).output();
        }
    }
}

/// Does what the system does when somebody clicks a notification: calls the class of the program, and starts that if it doesn't run.
fn click_from_outside(class: u128, words: &str) {
    use std::ffi::c_void;
    use windows_sys::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl, PCWSTR};
    #[repr(C)]
    struct Callback {
        base: IUnknown_Vtbl,
        activate:
            unsafe extern "system" fn(*mut c_void, PCWSTR, PCWSTR, *const c_void, u32) -> HRESULT,
    }
    const CALLBACK: GUID = GUID::from_u128(0x53e31837_6600_4a81_9395_75cffe746f94);
    let (id, words) = (wide("org.mosaic.Probe"), wide(words));
    let mut object: *mut c_void = null_mut();
    // SAFETY: the types are those of the interface, and the strings end with zero.
    unsafe {
        CoInitializeEx(null_mut(), COINIT_MULTITHREADED as u32);
        let result = CoCreateInstance(
            &GUID::from_u128(class),
            null_mut(),
            CLSCTX_LOCAL_SERVER,
            &CALLBACK,
            &raw mut object,
        );
        assert!(result >= 0, "no object: {result:#x}");
        let methods = &**object.cast::<*const Callback>();
        let result = (methods.activate)(object, id.as_ptr(), words.as_ptr(), null_mut(), 0);
        assert!(result >= 0, "not called: {result:#x}");
        (methods.base.Release)(object);
    }
}

#[test]
fn a_click_on_a_notification_of_another_run_tells_its_place() {
    let _alone = alone();
    if in_wine() || std::env::var_os("CI").is_none() {
        left_out("others may use this computer: `CI` isn't set");
        return;
    }
    const CLASS: u128 = 0x8d1f0c52_60a4_4be5_9a37_5d1e6b0c7a21;
    let folder = Folder::new("clicked");
    // The system starts it with variables of its own, so a script says where the lines go.
    let (script, log) = (folder.join("start.cmd"), folder.join("log.txt"));
    let lines = format!(
        "@set PROBE_LOG={}\r\n@set PROBE_SECONDS=20\r\n@\"{}\" %*\r\n",
        log.display(),
        probe_path(".exe").display()
    );
    std::fs::write(&script, lines).unwrap();
    let class = "{8D1F0C52-60A4-4BE5-9A37-5D1E6B0C7A21}";
    let mut registered = Registered(Vec::new());
    registered.set(
        r"AppUserModelId\org.mosaic.Probe",
        Some("CustomActivator"),
        class,
    );
    let server = format!("cmd.exe /c \"{}\"", script.display());
    registered.set(&format!(r"CLSID\{class}\LocalServer32"), None, &server);

    // One that runs.
    let mut d = Desktop::start(&[]);
    click_from_outside(CLASS, "default|old|7|0|/chats/7|a");
    d.probe.wait_for(&[r#"notice Place("/chats/7|a")"#]);
    // A button of another run opens it, too, and one without a place says nothing.
    click_from_outside(CLASS, "1|old|7|0|/chats/8");
    d.probe.wait_for(&[r#"notice Place("/chats/8")"#]);
    click_from_outside(CLASS, "default");
    let soon = Duration::from_millis(500);
    assert_eq!(d.probe.wait(&["notice"], soon), None);
    drop(d);

    // One that has ended.
    click_from_outside(CLASS, "default|old|7|0|/chats/9");
    until("the program was started for it", || {
        std::fs::read_to_string(&log).is_ok_and(|text| text.contains(r#"notice Place("/chats/9")"#))
    });
    until("it has ended", || {
        std::fs::read_to_string(&log).is_ok_and(|text| text.lines().any(|l| l.starts_with("end ")))
    });
}
