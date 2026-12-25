//! Keys.

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::window::Window;
use super::{State, message_time};
use crate::event::{Event, Ime, Key};
use crate::key::{
    Modifiers, NamedKey, Physical, base_character, from_scan_code, named_from_physical,
};

/// What is remembered between messages.
#[derive(Default)]
pub(super) struct Keyboard {
    modifiers: Modifiers,
    /// The layout that `alt_gr` is about.
    layout: usize,
    /// Whether the right Alt key types other characters.
    alt_gr: bool,
    /// The first half of a character that comes in two messages.
    half: Option<u16>,
}

/// None for messages that aren't about keys. The inner value is none when the system should have the message, too.
pub(super) fn handle(
    state: &State,
    window: &Window,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> Option<Option<LRESULT>> {
    match message {
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
            let system = matches!(message, WM_SYSKEYDOWN | WM_SYSKEYUP);
            let down = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
            key(state, window, w as VIRTUAL_KEY, l, down, system);
            // The system closes the window with Alt+F4 and opens its menu with Alt+Space. F10 would wait for a menu.
            let theirs = system && w as VIRTUAL_KEY != VK_F10;
            Some(if theirs { None } else { Some(0) })
        }
        // Text that didn't come from a key: from another program, or from the window with emojis.
        WM_CHAR | WM_UNICHAR => {
            if message == WM_UNICHAR && w as u32 == UNICODE_NOCHAR {
                return Some(Some(1));
            }
            let text = match u16::try_from(w) {
                Ok(unit) => take_text(state, &[unit]),
                Err(_) => char::from_u32(w as u32)
                    .map(String::from)
                    .unwrap_or_default(),
            };
            if !text.is_empty() && window.text_input.borrow().is_some() {
                window.event(Event::Ime(Ime::Commit {
                    text,
                    replace: None,
                }));
            }
            Some(Some(0))
        }
        WM_DEADCHAR | WM_SYSDEADCHAR => Some(Some(0)),
        WM_INPUTLANGCHANGE => {
            state.keyboard.borrow_mut().layout = 0;
            Some(None)
        }
        _ => None,
    }
}

/// Whether a key is held, as of the message that is being handled.
fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: no pointers.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

/// The modifier keys as of the last message.
pub(super) fn modifiers() -> Modifiers {
    super::state()
        .map(|s| s.keyboard.borrow().modifiers)
        .unwrap_or_default()
}

/// Reads them, and tells the program if they are different.
pub(super) fn update_modifiers(window: &Window) {
    let Some(state) = super::state() else { return };
    let mut new = Modifiers {
        shift: held(VK_SHIFT),
        control: held(VK_CONTROL),
        alt: held(VK_MENU),
        meta: held(VK_LWIN) || held(VK_RWIN),
    };
    // Where the right Alt key types other characters, the system pretends that the left Control key is held with it.
    if new.control && new.alt && held(VK_RMENU) && has_alt_gr(&state) {
        new.control = held(VK_RCONTROL);
        new.alt = held(VK_LMENU);
    }
    let old = std::mem::replace(&mut state.keyboard.borrow_mut().modifiers, new);
    if old != new {
        window.event(Event::Modifiers(new));
    }
}

fn layout() -> HKL {
    // SAFETY: 0 is the current thread.
    unsafe { GetKeyboardLayout(0) }
}

/// Whether the layout has characters for Control and Alt together.
fn has_alt_gr(state: &State) -> bool {
    let layout = layout();
    let mut keyboard = state.keyboard.borrow_mut();
    if keyboard.layout != layout as usize {
        keyboard.layout = layout as usize;
        let mut keys = [0; 256];
        for key in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
            keys[usize::from(key)] = 0x80;
        }
        keyboard.alt_gr = (0x20..=0xfe).any(|key| {
            // The one for characters by their numbers is no key.
            key != VK_PACKET
                && character(key, 0, &keys, layout)
                    .0
                    .chars()
                    .any(|c| !c.is_control())
        });
    }
    keyboard.alt_gr
}

/// What a key types while others are held, and whether that is an accent for the next character. Leaves accents that wait alone.
fn character(key: VIRTUAL_KEY, scan: u32, keys: &[u8; 256], layout: HKL) -> (String, bool) {
    const LEAVE_STATE: u32 = 1 << 2;
    let mut text = [0u16; 8];
    // SAFETY: 256 keys, and as much room as is said.
    let n = unsafe {
        ToUnicodeEx(
            u32::from(key),
            scan,
            keys.as_ptr(),
            text.as_mut_ptr(),
            text.len() as i32,
            LEAVE_STATE,
            layout,
        )
    };
    let len = n.unsigned_abs() as usize;
    (
        String::from_utf16_lossy(&text[..len.min(text.len())]),
        n < 0,
    )
}

/// Text from character messages, once it is complete, without control characters.
fn take_text(state: &State, units: &[u16]) -> String {
    let half = state.keyboard.borrow_mut().half.take();
    let mut all: Vec<u16> = half.into_iter().chain(units.iter().copied()).collect();
    if let Some(&last) = all.last()
        && (0xd800..0xdc00).contains(&last)
    {
        state.keyboard.borrow_mut().half = all.pop();
    }
    String::from_utf16_lossy(&all)
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

/// The characters that the system has made from the key that was just pressed. They are waiting in the queue.
fn typed(window: &Window) -> (Vec<u16>, Option<char>) {
    let mut text = Vec::new();
    let mut accent = None;
    // SAFETY: a message is plain data, and valid for writing. The window exists.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        for (first, last) in [(WM_CHAR, WM_DEADCHAR), (WM_SYSCHAR, WM_SYSDEADCHAR)] {
            while PeekMessageW(&raw mut message, window.handle, first, last, PM_REMOVE) != 0 {
                if matches!(message.message, WM_DEADCHAR | WM_SYSDEADCHAR) {
                    accent = char::from_u32(message.wParam as u32);
                } else {
                    text.push(message.wParam as u16);
                }
            }
        }
    }
    (text, accent)
}

fn key(state: &State, window: &Window, key: VIRTUAL_KEY, l: LPARAM, down: bool, system: bool) {
    update_modifiers(window);
    let (typed, accent) = if down && key != VK_PROCESSKEY && (!system || key != VK_SPACE) {
        typed(window)
    } else {
        (Vec::new(), None)
    };
    if key == VK_PACKET {
        // Characters by their numbers, from other programs and on-screen keyboards.
        let text = if down {
            take_text(state, &typed)
        } else {
            String::new()
        };
        if !text.is_empty() {
            let event = if window.text_input.borrow().is_some() {
                Event::Ime(Ime::Commit {
                    text,
                    replace: None,
                })
            } else {
                Event::Key(Key {
                    pressed: true,
                    named: NamedKey::Character,
                    character: text.clone(),
                    base: text.to_lowercase(),
                    text,
                    time: message_time(),
                    ..Key::default()
                })
            };
            window.event(event);
        }
        return;
    }
    let layout = layout();
    let mut scan = (l >> 16) as u32 & 0xff;
    let mut extended = l & 1 << 24 != 0;
    if scan == 0 {
        // Made up by a program that doesn't care where the key is.
        // SAFETY: no pointers.
        let code = unsafe { MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC_EX, layout) };
        scan = code & 0xff;
        extended = code & 0xff00 != 0;
    }
    let physical = from_scan_code(scan, extended);
    let modifiers = state.keyboard.borrow().modifiers;
    let mut named = named(key, physical);
    let mut text = String::new();
    let (mut character, mut base) = (String::new(), String::new());
    let shortcut = modifiers.shortcut();
    if named == NamedKey::Character || named == NamedKey::Space {
        let mut keys = [0u8; 256];
        // SAFETY: room for 256 keys.
        unsafe { GetKeyboardState(keys.as_mut_ptr()) };
        if modifiers.control || modifiers.alt {
            // The key itself, not what the system makes of it.
            for held in [
                VK_CONTROL,
                VK_LCONTROL,
                VK_RCONTROL,
                VK_MENU,
                VK_LMENU,
                VK_RMENU,
            ] {
                keys[usize::from(held)] = 0;
            }
        }
        let (on_key, dead) = self::character(key, scan, &keys, layout);
        base = base_character(&self::character(key, scan, &[0; 256], layout).0, physical);
        if !shortcut && !modifiers.alt {
            text = take_text(state, &typed);
        }
        if let Some(accent) = accent {
            named = NamedKey::Dead;
            character = accent.to_string();
        } else {
            if dead && text.is_empty() {
                named = NamedKey::Dead;
            }
            character = on_key;
        }
        if shortcut {
            // A letter with an accent, too: it types nothing now.
            named = if character == " " {
                NamedKey::Space
            } else {
                NamedKey::Character
            };
        }
        if named == NamedKey::Character && character.is_empty() && text.is_empty() {
            named = NamedKey::Other;
        }
        if named == NamedKey::Space {
            character.clear();
            base.clear();
        }
    }
    if named == NamedKey::Process && window.text_input.borrow().is_none() {
        named = NamedKey::Other;
    }
    window.event(Event::Key(Key {
        pressed: down,
        named,
        character,
        base,
        text,
        physical,
        repeat: down && l & 1 << 30 != 0,
        shortcut,
        modifiers,
        time: message_time(),
    }));
}

/// What a key means.
fn named(key: VIRTUAL_KEY, physical: Physical) -> NamedKey {
    use NamedKey as N;
    match key {
        VK_RETURN => N::Enter,
        VK_TAB => N::Tab,
        VK_SPACE => N::Space,
        VK_ESCAPE => N::Escape,
        VK_BACK => N::Backspace,
        VK_DELETE => N::Delete,
        VK_UP => N::Up,
        VK_DOWN => N::Down,
        VK_LEFT => N::Left,
        VK_RIGHT => N::Right,
        VK_HOME => N::Home,
        VK_END => N::End,
        VK_PRIOR => N::PageUp,
        VK_NEXT => N::PageDown,
        VK_INSERT => N::Insert,
        VK_APPS => N::Menu,
        VK_F1..=VK_F24 => N::function(u32::from(key - VK_F1)),
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => N::Shift,
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => N::Control,
        VK_MENU | VK_LMENU | VK_RMENU => {
            let alt_gr =
                physical == Physical::AltRight && super::state().is_some_and(|s| has_alt_gr(&s));
            if alt_gr { N::AltGraph } else { N::Alt }
        }
        VK_LWIN | VK_RWIN => N::Meta,
        VK_CAPITAL => N::CapsLock,
        VK_NUMLOCK => N::NumLock,
        VK_SCROLL => N::ScrollLock,
        VK_SNAPSHOT => N::PrintScreen,
        VK_PAUSE => N::Pause,
        VK_BROWSER_BACK => N::Back,
        VK_BROWSER_FORWARD => N::Forward,
        VK_MEDIA_PLAY_PAUSE => N::MediaPlayPause,
        VK_MEDIA_STOP => N::MediaStop,
        VK_MEDIA_NEXT_TRACK => N::MediaNext,
        VK_MEDIA_PREV_TRACK => N::MediaPrevious,
        VK_VOLUME_UP => N::VolumeUp,
        VK_VOLUME_DOWN => N::VolumeDown,
        VK_VOLUME_MUTE => N::VolumeMute,
        VK_PROCESSKEY => N::Process,
        VK_KANA | VK_JUNJA | VK_FINAL | VK_KANJI | VK_CONVERT | VK_NONCONVERT | VK_ACCEPT
        | VK_MODECHANGE => N::Other,
        _ => named_from_physical(physical).unwrap_or(N::Character),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_keys_and_places() {
        // The number pad with and without its lock.
        assert_eq!(named(VK_NUMPAD8, Physical::Numpad8), NamedKey::Character);
        assert_eq!(named(VK_UP, Physical::Numpad8), NamedKey::Up);
        assert_eq!(named(VK_F13, Physical::F13), NamedKey::F13);
        assert_eq!(named(VK_OEM_3, Physical::Backquote), NamedKey::Character);
        // Unknown to us by its number, but not by its place.
        assert_eq!(named(0xff, Physical::Pause), NamedKey::Pause);
    }
}
