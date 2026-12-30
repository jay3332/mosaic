//! What can only be tried from inside the program: input methods, and things dropped on a window.

use crate::left_out::left_out;
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, POINT, POINTL};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_MOVE, OleGetClipboard,
};
use windows_sys::Win32::UI::Input::Ime::{
    CPS_COMPLETE, ImmGetContext, ImmNotifyIME, ImmReleaseContext, ImmSetCompositionStringW,
    NI_COMPOSITIONSTR, SCS_SETSTR,
};
use windows_sys::Win32::UI::Shell::DROPFILES;

use super::com::{Com, IDataObject};
use super::{drop, single, state, wide};
use crate::app::{App, Target};
use crate::event::{Drop, Event, Ime, Notice};
use crate::geometry::{Damage, Point, Rect};
use crate::options::{Options, TextInput, WindowId, WindowOptions};
use crate::shell::Shell;

type Step = Box<dyn FnMut(&mut Shell, WindowId, HWND)>;

/// Opens a window, does something once it is there, and remembers what happens.
struct Test {
    step: Option<Step>,
    events: Rc<RefCell<Vec<Event>>>,
    window: Option<WindowId>,
}

impl App for Test {
    fn start(&mut self, cx: &mut Shell) {
        self.window = cx.open_window(WindowOptions::default()).ok();
    }

    fn event(&mut self, _: &mut Shell, _: WindowId, event: Event) {
        self.events.borrow_mut().push(event);
    }

    fn frame(&mut self, cx: &mut Shell, _: WindowId, _: Target<'_>) -> Damage {
        cx.waker().wake();
        Damage::ALL
    }

    fn wake(&mut self, cx: &mut Shell) {
        match (self.window, self.step.take()) {
            (Some(id), Some(mut step)) => {
                let window = state().unwrap().window(id).unwrap().handle;
                step(cx, id, window);
                // Then the messages.
                cx.wake_at(Some(cx.now() + 200.0));
            }
            _ => cx.quit(),
        }
    }
}

/// Runs a program that does this, and returns the events. Not on several threads at once, because there is one clipboard.
fn events(step: impl FnMut(&mut Shell, WindowId, HWND) + 'static) -> Vec<Event> {
    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _alone = ALONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let events = Rc::new(RefCell::new(Vec::new()));
    let test = Test {
        step: Some(Box::new(step)),
        events: events.clone(),
        window: None,
    };
    crate::run(Options::default(), test).unwrap();
    events.take()
}

/// A program that is there only once, and is started again as soon as it runs.
#[test]
fn a_second_start_hands_over() {
    fn options(addresses: &[&str]) -> Options {
        Options {
            id: "org.mosaic.Once".into(),
            once: Some(addresses.iter().map(|a| (*a).to_owned()).collect()),
            ..Options::default()
        }
    }
    struct Once(
        Rc<RefCell<Vec<Notice>>>,
        Rc<RefCell<Option<std::thread::JoinHandle<bool>>>>,
    );
    impl App for Once {
        fn start(&mut self, cx: &mut Shell) {
            cx.open_window(WindowOptions::default()).unwrap();
            cx.wake_at(Some(cx.now() + 10_000.0));
            let again = || single::is_elsewhere(&options(&["todo:/lists/7", r"C:\a ü.todo"]));
            *self.1.borrow_mut() = Some(std::thread::spawn(again));
        }
        fn event(&mut self, _: &mut Shell, _: WindowId, _: Event) {}
        fn frame(&mut self, _: &mut Shell, _: WindowId, _: Target<'_>) -> Damage {
            Damage::ALL
        }
        fn notice(&mut self, cx: &mut Shell, notice: Notice) {
            if matches!(notice, Notice::Open(_)) {
                self.0.borrow_mut().push(notice);
                cx.quit();
            }
        }
        fn wake(&mut self, cx: &mut Shell) {
            cx.quit();
        }
    }
    let (notices, again) = (Rc::default(), Rc::default());
    crate::run(options(&[]), Once(Rc::clone(&notices), Rc::clone(&again))).unwrap();
    assert!(again.take().expect("it was started").join().unwrap());
    let addresses = ["todo:/lists/7", r"C:\a ü.todo"].map(str::to_owned);
    assert_eq!(notices.take(), [Notice::Open(addresses.to_vec())]);
}

fn in_wine() -> bool {
    // SAFETY: strings that end with zero. The function is only looked for.
    unsafe {
        GetProcAddress(
            GetModuleHandleA(c"ntdll.dll".as_ptr().cast()),
            c"wine_get_version".as_ptr().cast(),
        )
        .is_some()
    }
}

/// Only Wine's input method lets a program write into it. `tests/windows.rs` types with the one of Windows.
#[test]
fn compositions() {
    if !in_wine() {
        left_out("this isn't Wine");
        return;
    }
    let possible = Rc::new(RefCell::new(true));
    let ok = possible.clone();
    let events = events(move |cx, id, window| {
        // SAFETY: the window exists.
        assert!(
            unsafe { ImmGetContext(window) }.is_null(),
            "there is an input method without a field"
        );
        cx.set_text_input(
            id,
            Some(TextInput {
                caret: Rect::new(10.0, 10.0, 1.0, 20.0),
                ..TextInput::default()
            }),
        );
        let text: Vec<u16> = "に😀".encode_utf16().collect();
        // SAFETY: the context is valid, and the text as long as is said.
        unsafe {
            let context = ImmGetContext(window);
            assert!(!context.is_null());
            let bytes = text.len() as u32 * 2;
            let set = ImmSetCompositionStringW(
                context,
                SCS_SETSTR,
                text.as_ptr().cast(),
                bytes,
                null_mut(),
                0,
            );
            *ok.borrow_mut() = set != 0;
            ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_COMPLETE, 0);
            ImmReleaseContext(window, context);
        }
    });
    if !possible.take() {
        left_out("the current layout has no input method");
        return;
    }
    let texts: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::Ime(ime) => Some(ime.clone()),
            _ => None,
        })
        .collect();
    let preedit = texts.iter().find_map(|i| match i {
        Ime::Preedit { text, cursor, .. } => Some((text.as_str(), cursor.clone())),
        _ => None,
    });
    let (text, cursor) = preedit.expect("no composition");
    assert_eq!(text, "に😀");
    assert!(cursor.is_some_and(|c| c.end <= text.len()));
    let commit = Ime::Commit {
        text: "に😀".into(),
        replace: None,
    };
    assert_eq!(
        texts.iter().filter(|t| **t == commit).count(),
        1,
        "{texts:?}"
    );
}

/// Puts memory on the clipboard, and gets it back as the kind of object that is dropped.
fn data(window: HWND, format: u16, bytes: &[u8]) -> Com<IDataObject> {
    // SAFETY: the memory is as large as the data, and the clipboard takes it.
    unsafe {
        // Programs of the system look into it after every change, and then nobody else can.
        let open = (0..100).any(|_| {
            OpenClipboard(window) != 0 || {
                std::thread::sleep(std::time::Duration::from_millis(20));
                false
            }
        });
        assert!(open);
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        GlobalLock(memory)
            .cast::<u8>()
            .copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        GlobalUnlock(memory);
        assert!(!SetClipboardData(u32::from(format), memory).is_null());
        CloseClipboard();
        let mut object = null_mut();
        let result = OleGetClipboard(&raw mut object);
        Com::from(result, object).unwrap()
    }
}

/// The clipboard's object only reads when it is asked, and at times another program has the clipboard open then. So until it could be read.
fn dropped(format: u16, bytes: &[u8], allowed: u32) -> (Vec<Drop>, u32) {
    let mut result = play(format, bytes.to_vec(), allowed);
    for _ in 0..20 {
        if matches!(
            result.0[..],
            [Drop::Over(_), Drop::Over(_), Drop::Dropped { .. }]
        ) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        result = play(format, bytes.to_vec(), allowed);
    }
    result
}

fn play(format: u16, bytes: Vec<u8>, allowed: u32) -> (Vec<Drop>, u32) {
    let effect = Rc::new(RefCell::new(0));
    let result = effect.clone();
    let events = events(move |_, id, window| {
        let data = data(window, format, &bytes);
        let mut at = POINT { x: 30, y: 40 };
        // SAFETY: the window exists.
        unsafe { ClientToScreen(window, &raw mut at) };
        let at = POINTL { x: at.x, y: at.y };
        let target = state().unwrap().window(id).unwrap().drop_target.get();
        assert!(!target.is_null());
        *result.borrow_mut() = drop::play(target.cast::<c_void>(), data.this(), at, allowed);
    });
    let events = events.into_iter().filter_map(|e| match e {
        Event::Drop(drop) => Some(drop),
        _ => None,
    });
    (events.collect(), effect.take())
}

#[test]
fn files_and_text_are_dropped() {
    let position = Point::new(30.0, 40.0);
    let list = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: 0,
        fWide: 1,
    };
    // SAFETY: a structure without gaps.
    let mut bytes = unsafe {
        std::slice::from_raw_parts((&raw const list).cast::<u8>(), size_of::<DROPFILES>())
    }
    .to_vec();
    let names = [r"C:\one.txt", r"C:\Ordner\zwei ü.txt"];
    bytes.extend(
        names
            .iter()
            .flat_map(|n| wide(n))
            .chain([0])
            .flat_map(u16::to_le_bytes),
    );
    let (events, effect) = dropped(CF_HDROP, &bytes, DROPEFFECT_COPY | DROPEFFECT_MOVE);
    assert_eq!(effect, DROPEFFECT_COPY);
    let files = names.iter().map(PathBuf::from).collect();
    let end = Drop::Dropped {
        position,
        files,
        text: None,
    };
    assert_eq!(events, [Drop::Over(position), Drop::Over(position), end]);

    let text = wide("a\r\nü").into_iter().flat_map(u16::to_le_bytes);
    let text: Vec<u8> = text.collect();
    let (events, _) = dropped(CF_UNICODETEXT, &text, DROPEFFECT_COPY);
    let end = Drop::Dropped {
        position,
        files: Vec::new(),
        text: Some("a\nü".into()),
    };
    assert_eq!(events.last(), Some(&end));

    // A picture can't be used: nothing is said, and nothing accepted.
    const CF_DIB: u16 = 8;
    let (events, effect) = play(CF_DIB, vec![0; 64], DROPEFFECT_COPY);
    assert_eq!((events.contains(&Drop::Over(position)), effect), (false, 0));
}
