//! Keys: what they mean and where they are.

/// Modifier keys held down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Control.
    pub control: bool,
    /// Alt, or Option on Apple systems. AltGr isn't Alt.
    pub alt: bool,
    /// Command on Apple systems, the Windows or Super key elsewhere.
    pub meta: bool,
}

impl Modifiers {
    /// Whether the key for shortcuts on this platform is held: Command on Apple systems, Control elsewhere.
    pub const fn shortcut(self) -> bool {
        if cfg!(target_vendor = "apple") {
            self.meta
        } else {
            self.control
        }
    }
}

/// What a key means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // The names say it.
pub enum NamedKey {
    /// It has a character: see [`Key::character`](crate::Key::character).
    Character,
    /// An accent that joins the next character.
    Dead,
    /// The input method uses it. What it types arrives as [`Ime`](crate::Ime) events.
    Process,
    Enter,
    Tab,
    Space,
    Escape,
    Backspace,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    /// The key that opens a context menu.
    Menu,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    Shift,
    Control,
    Alt,
    AltGraph,
    Meta,
    CapsLock,
    NumLock,
    ScrollLock,
    PrintScreen,
    Pause,
    /// Back, on a keyboard with browser keys, or as Android's button or gesture. There it is up to the program what it means, also when there is
    /// nowhere to go back to: then it closes its window or minimizes it.
    Back,
    Forward,
    MediaPlayPause,
    MediaStop,
    MediaNext,
    MediaPrevious,
    VolumeUp,
    VolumeDown,
    VolumeMute,
    /// Anything else.
    #[default]
    Other,
}

const FUNCTION_KEYS: [NamedKey; 24] = [
    NamedKey::F1,
    NamedKey::F2,
    NamedKey::F3,
    NamedKey::F4,
    NamedKey::F5,
    NamedKey::F6,
    NamedKey::F7,
    NamedKey::F8,
    NamedKey::F9,
    NamedKey::F10,
    NamedKey::F11,
    NamedKey::F12,
    NamedKey::F13,
    NamedKey::F14,
    NamedKey::F15,
    NamedKey::F16,
    NamedKey::F17,
    NamedKey::F18,
    NamedKey::F19,
    NamedKey::F20,
    NamedKey::F21,
    NamedKey::F22,
    NamedKey::F23,
    NamedKey::F24,
];

impl NamedKey {
    /// F1 for 0, up to F24 for 23.
    pub(crate) fn function(index: u32) -> Self {
        FUNCTION_KEYS
            .get(index as usize)
            .copied()
            .unwrap_or(Self::Other)
    }
}

macro_rules! physical {
    ($($(#[$doc:meta])* $name:ident = $hid:literal $($us:literal)?,)*) => {
        /// Where a key is, whatever the layout: named after what it types on a US keyboard, as `KeyboardEvent.code` on the web.
        /// The numbers are USB keyboard usages, with others from 0xf0 on for keys that have none.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
        #[repr(u8)]
        #[allow(missing_docs)] // The names say it.
        pub enum Physical {
            /// Not known.
            #[default]
            Unidentified = 0,
            $($(#[$doc])* $name = $hid,)*
        }

        impl Physical {
            pub(crate) fn from_code(code: u8) -> Self {
                match code {
                    $($hid => Self::$name,)*
                    _ => Self::Unidentified,
                }
            }

            /// What the key types on a US keyboard without modifiers, if it types something.
            pub fn us_character(self) -> Option<char> {
                match self {
                    $($(Self::$name => Some($us),)?)*
                    _ => None,
                }
            }
        }
    };
}

physical! {
    KeyA = 0x04 'a', KeyB = 0x05 'b', KeyC = 0x06 'c', KeyD = 0x07 'd', KeyE = 0x08 'e', KeyF = 0x09 'f', KeyG = 0x0a 'g',
    KeyH = 0x0b 'h', KeyI = 0x0c 'i', KeyJ = 0x0d 'j', KeyK = 0x0e 'k', KeyL = 0x0f 'l', KeyM = 0x10 'm', KeyN = 0x11 'n',
    KeyO = 0x12 'o', KeyP = 0x13 'p', KeyQ = 0x14 'q', KeyR = 0x15 'r', KeyS = 0x16 's', KeyT = 0x17 't', KeyU = 0x18 'u',
    KeyV = 0x19 'v', KeyW = 0x1a 'w', KeyX = 0x1b 'x', KeyY = 0x1c 'y', KeyZ = 0x1d 'z',
    Digit1 = 0x1e '1', Digit2 = 0x1f '2', Digit3 = 0x20 '3', Digit4 = 0x21 '4', Digit5 = 0x22 '5', Digit6 = 0x23 '6',
    Digit7 = 0x24 '7', Digit8 = 0x25 '8', Digit9 = 0x26 '9', Digit0 = 0x27 '0',
    Enter = 0x28, Escape = 0x29, Backspace = 0x2a, Tab = 0x2b, Space = 0x2c ' ',
    Minus = 0x2d '-', Equal = 0x2e '=', BracketLeft = 0x2f '[', BracketRight = 0x30 ']', Backslash = 0x31 '\\',
    Semicolon = 0x33 ';', Quote = 0x34 '\'', Backquote = 0x35 '`', Comma = 0x36 ',', Period = 0x37 '.', Slash = 0x38 '/',
    CapsLock = 0x39,
    F1 = 0x3a, F2 = 0x3b, F3 = 0x3c, F4 = 0x3d, F5 = 0x3e, F6 = 0x3f, F7 = 0x40, F8 = 0x41, F9 = 0x42, F10 = 0x43, F11 = 0x44,
    F12 = 0x45,
    PrintScreen = 0x46, ScrollLock = 0x47, Pause = 0x48, Insert = 0x49, Home = 0x4a, PageUp = 0x4b, Delete = 0x4c, End = 0x4d,
    PageDown = 0x4e, ArrowRight = 0x4f, ArrowLeft = 0x50, ArrowDown = 0x51, ArrowUp = 0x52, NumLock = 0x53,
    NumpadDivide = 0x54 '/', NumpadMultiply = 0x55 '*', NumpadSubtract = 0x56 '-', NumpadAdd = 0x57 '+', NumpadEnter = 0x58,
    Numpad1 = 0x59 '1', Numpad2 = 0x5a '2', Numpad3 = 0x5b '3', Numpad4 = 0x5c '4', Numpad5 = 0x5d '5', Numpad6 = 0x5e '6',
    Numpad7 = 0x5f '7', Numpad8 = 0x60 '8', Numpad9 = 0x61 '9', Numpad0 = 0x62 '0', NumpadDecimal = 0x63 '.',
    /// Next to the left Shift key on ISO keyboards.
    IntlBackslash = 0x64,
    ContextMenu = 0x65, Power = 0x66, NumpadEqual = 0x67 '=',
    F13 = 0x68, F14 = 0x69, F15 = 0x6a, F16 = 0x6b, F17 = 0x6c, F18 = 0x6d, F19 = 0x6e, F20 = 0x6f, F21 = 0x70, F22 = 0x71,
    F23 = 0x72, F24 = 0x73,
    AudioVolumeMute = 0x7f, AudioVolumeUp = 0x80, AudioVolumeDown = 0x81, NumpadComma = 0x85 ',',
    IntlRo = 0x87, KanaMode = 0x88, IntlYen = 0x89, Convert = 0x8a, NonConvert = 0x8b, Lang1 = 0x90, Lang2 = 0x91,
    ControlLeft = 0xe0, ShiftLeft = 0xe1, AltLeft = 0xe2, MetaLeft = 0xe3, ControlRight = 0xe4, ShiftRight = 0xe5,
    AltRight = 0xe6, MetaRight = 0xe7,
    MediaPlayPause = 0xf0, MediaStop = 0xf1, MediaTrackNext = 0xf2, MediaTrackPrevious = 0xf3, BrowserBack = 0xf4,
    BrowserForward = 0xf5, Fn = 0xf6,
}

/// Linux key codes (`linux/input-event-codes.h`), which X11 (plus 8), Wayland and Android use. The first 89 are also the scan codes of
/// Windows.
#[cfg(any(all(unix, not(target_vendor = "apple")), windows, test))]
#[rustfmt::skip]
const EVDEV: [u8; 128] = [
    0x00, 0x29, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x2a, 0x2b, // Escape 1 … 0 - = Backspace Tab
    0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30, 0x28, 0xe0, 0x04, 0x16, // q … p [ ] Enter Control a s
    0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34, 0x35, 0xe1, 0x31, 0x1d, 0x1b, 0x06, 0x19, // d … l ; ' ` Shift \ z x c v
    0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xe5, 0x55, 0xe2, 0x2c, 0x39, 0x3a, 0x3b, 0x3c, 0x3d, 0x3e, // b n m , . / Shift * Alt Space Caps F1 …
    0x3f, 0x40, 0x41, 0x42, 0x43, 0x53, 0x47, 0x5f, 0x60, 0x61, 0x56, 0x5c, 0x5d, 0x5e, 0x57, 0x59, // F6 … F10 Num Scroll 7 8 9 - 4 5 6 + 1
    0x5a, 0x5b, 0x62, 0x63, 0x00, 0x00, 0x64, 0x44, 0x45, 0x87, 0x00, 0x00, 0x8a, 0x88, 0x8b, 0x00, // 2 3 0 . … IntlBackslash F11 F12 Ro … Convert
    0x58, 0xe4, 0x54, 0x46, 0xe6, 0x00, 0x4a, 0x52, 0x4b, 0x50, 0x4f, 0x4d, 0x51, 0x4e, 0x49, 0x4c, // Enter Control / PrtSc AltGr … Home …
    0x00, 0x7f, 0x81, 0x80, 0x66, 0x67, 0x00, 0x48, 0x00, 0x85, 0x90, 0x91, 0x89, 0xe3, 0xe7, 0x65, // Mute … Power = … Pause … Meta Menu
];

/// The key with a Linux code.
#[cfg(any(all(unix, not(target_vendor = "apple")), test))]
pub(crate) fn from_evdev(code: u32) -> Physical {
    Physical::from_code(match code {
        0..=127 => EVDEV[code as usize],
        158 => 0xf4,
        159 => 0xf5,
        163 => 0xf2,
        164 => 0xf0,
        165 => 0xf3,
        166 => 0xf1,
        183..=194 => (code - 183) as u8 + 0x68,
        _ => 0,
    })
}

/// The key with a Windows scan code.
#[cfg(any(windows, test))]
pub(crate) fn from_scan_code(code: u32, extended: bool) -> Physical {
    Physical::from_code(match (extended, code) {
        (false, 0x45) => 0x48,
        (false, 0x54) => 0x46,
        (false, 0x59) => 0x67,
        (false, 0x70) => 0x88,
        (false, 0x73) => 0x87,
        (false, 0x79) => 0x8a,
        (false, 0x7b) => 0x8b,
        (false, 0x7d) => 0x89,
        (false, 0x64..=0x6e) => (code - 0x64) as u8 + 0x68,
        (false, 0x76) => 0x73,
        (false, 0..=0x58) => EVDEV[code as usize],
        (true, 0x1c) => 0x58,
        (true, 0x1d) => 0xe4,
        (true, 0x35) => 0x54,
        (true, 0x37) => 0x46,
        (true, 0x38) => 0xe6,
        (true, 0x45) => 0x53,
        (true, 0x46) => 0x48,
        (true, 0x47) => 0x4a,
        (true, 0x48) => 0x52,
        (true, 0x49) => 0x4b,
        (true, 0x4b) => 0x50,
        (true, 0x4d) => 0x4f,
        (true, 0x4f) => 0x4d,
        (true, 0x50) => 0x51,
        (true, 0x51) => 0x4e,
        (true, 0x52) => 0x49,
        (true, 0x53) => 0x4c,
        (true, 0x5b) => 0xe3,
        (true, 0x5c) => 0xe7,
        (true, 0x5d) => 0x65,
        (true, 0x20) => 0x7f,
        (true, 0x2e) => 0x81,
        (true, 0x30) => 0x80,
        (true, 0x22) => 0xf0,
        (true, 0x24) => 0xf1,
        (true, 0x19) => 0xf2,
        (true, 0x10) => 0xf3,
        (true, 0x6a) => 0xf4,
        (true, 0x69) => 0xf5,
        _ => 0,
    })
}

/// The key with a macOS virtual key code.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn from_mac(code: u16) -> Physical {
    #[rustfmt::skip]
    const TABLE: [u8; 127] = [
        0x04, 0x16, 0x07, 0x09, 0x0b, 0x0a, 0x1d, 0x1b, 0x06, 0x19, 0x64, 0x05, 0x14, 0x1a, 0x08, 0x15, // a s d f h g z x c v § b q w e r
        0x1c, 0x17, 0x1e, 0x1f, 0x20, 0x21, 0x23, 0x22, 0x2e, 0x26, 0x24, 0x2d, 0x25, 0x27, 0x30, 0x12, // y t 1 2 3 4 6 5 = 9 7 - 8 0 ] o
        0x18, 0x2f, 0x0c, 0x13, 0x28, 0x0f, 0x0d, 0x34, 0x0e, 0x33, 0x31, 0x36, 0x38, 0x11, 0x10, 0x37, // u [ i p Return l j ' k ; \ , / n m .
        0x2b, 0x2c, 0x35, 0x2a, 0x00, 0x29, 0xe7, 0xe3, 0xe1, 0x39, 0xe2, 0xe0, 0xe5, 0xe6, 0xe4, 0xf6, // Tab Space ` Backspace … Escape …
        0x6c, 0x63, 0x00, 0x55, 0x00, 0x57, 0x00, 0x53, 0x80, 0x81, 0x7f, 0x54, 0x58, 0x00, 0x56, 0x6d, // F17 . * + Clear volume / Enter - F18
        0x6e, 0x67, 0x62, 0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x6f, 0x60, 0x61, 0x89, 0x87, 0x85, // F19 = 0 … 7 F20 8 9 Yen Ro ,
        0x3e, 0x3f, 0x40, 0x3c, 0x41, 0x42, 0x91, 0x44, 0x90, 0x68, 0x6b, 0x69, 0x00, 0x43, 0x65, 0x45, // F5 F6 F7 F3 F8 F9 Eisu F11 Kana F13 …
        0x00, 0x6a, 0x49, 0x4a, 0x4b, 0x4c, 0x3d, 0x4d, 0x3b, 0x4e, 0x3a, 0x50, 0x4f, 0x51, 0x52,       // F15 Help Home PageUp Delete F4 End …
    ];
    Physical::from_code(TABLE.get(usize::from(code)).copied().unwrap_or(0))
}

/// The key with a USB usage on the keyboard page, as iOS reports them.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn from_usage(usage: i64) -> Physical {
    match u8::try_from(usage) {
        // From 0xf0 on are our own numbers.
        Ok(code @ 1..=0xe7) => Physical::from_code(code),
        _ => Physical::Unidentified,
    }
}

/// The meaning of a key that has the same one in every layout.
pub(crate) fn named_from_physical(key: Physical) -> Option<NamedKey> {
    use NamedKey as N;
    use Physical as P;
    Some(match key {
        P::Enter | P::NumpadEnter => N::Enter,
        P::Tab => N::Tab,
        P::Space => N::Space,
        P::Escape => N::Escape,
        P::Backspace => N::Backspace,
        P::Delete => N::Delete,
        P::ArrowUp => N::Up,
        P::ArrowDown => N::Down,
        P::ArrowLeft => N::Left,
        P::ArrowRight => N::Right,
        P::Home => N::Home,
        P::End => N::End,
        P::PageUp => N::PageUp,
        P::PageDown => N::PageDown,
        P::Insert => N::Insert,
        P::ContextMenu => N::Menu,
        P::ShiftLeft | P::ShiftRight => N::Shift,
        P::ControlLeft | P::ControlRight => N::Control,
        P::AltLeft | P::AltRight => N::Alt,
        P::MetaLeft | P::MetaRight => N::Meta,
        P::CapsLock => N::CapsLock,
        P::NumLock => N::NumLock,
        P::ScrollLock => N::ScrollLock,
        P::PrintScreen => N::PrintScreen,
        P::Pause => N::Pause,
        P::BrowserBack => N::Back,
        P::BrowserForward => N::Forward,
        P::MediaPlayPause => N::MediaPlayPause,
        P::MediaStop => N::MediaStop,
        P::MediaTrackNext => N::MediaNext,
        P::MediaTrackPrevious => N::MediaPrevious,
        P::AudioVolumeUp => N::VolumeUp,
        P::AudioVolumeDown => N::VolumeDown,
        P::AudioVolumeMute => N::VolumeMute,
        _ => {
            let code = key as u32;
            return match code {
                0x3a..=0x45 => Some(N::function(code - 0x3a)),
                0x68..=0x73 => Some(N::function(code - 0x68 + 12)),
                _ => None,
            };
        }
    })
}

/// The character that shortcuts are named after, from the one that a key types without any other key. On a Greek or Russian
/// layout Control+C has to work too, so what no Latin keyboard has is replaced by the character on a US keyboard.
pub(crate) fn base_character(plain: &str, physical: Physical) -> String {
    let is_latin = |c: char| c < '\u{250}' || ('\u{1e00}'..='\u{1eff}').contains(&c);
    match physical.us_character() {
        Some(c) if plain.is_empty() || !plain.chars().all(is_latin) => c.to_string(),
        _ => plain.to_lowercase(),
    }
}

/// The same where the system only says what a key types with the Shift that is held. For a letter that is enough. For a sign
/// it is the one on a US keyboard.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn base_without_shift(typed: &str, shift: bool, physical: Physical) -> String {
    let small = typed.to_lowercase();
    let is_letter = small != typed;
    base_character(if shift && !is_letter { "" } else { &small }, physical)
}

/// The meaning of an X11 key symbol, which xkbcommon uses too, except for characters.
#[cfg(any(
    all(unix, not(target_vendor = "apple"), not(target_os = "android")),
    test
))]
pub(crate) fn named_from_keysym(sym: u32) -> NamedKey {
    use NamedKey as N;
    match sym {
        0xff0d | 0xff8d => N::Enter,
        0xff09 | 0xfe20 | 0xff89 => N::Tab,
        0x20 | 0xff80 => N::Space,
        0xff1b => N::Escape,
        0xff08 => N::Backspace,
        0xffff | 0xff9f => N::Delete,
        0xff52 | 0xff97 => N::Up,
        0xff54 | 0xff99 => N::Down,
        0xff51 | 0xff96 => N::Left,
        0xff53 | 0xff98 => N::Right,
        0xff50 | 0xff95 => N::Home,
        0xff57 | 0xff9c => N::End,
        0xff55 | 0xff9a => N::PageUp,
        0xff56 | 0xff9b => N::PageDown,
        0xff63 | 0xff9e => N::Insert,
        0xff67 => N::Menu,
        0xffbe..=0xffd5 => N::function(sym - 0xffbe),
        0xffe1 | 0xffe2 => N::Shift,
        0xffe3 | 0xffe4 => N::Control,
        0xffe7..=0xffea => N::Alt,
        0xffeb..=0xffee => N::Meta,
        0xfe03 | 0xff7e => N::AltGraph,
        0xffe5 | 0xffe6 => N::CapsLock,
        0xff7f => N::NumLock,
        0xff14 => N::ScrollLock,
        0xff61 | 0xff15 => N::PrintScreen,
        0xff13 => N::Pause,
        0x1008_ff26 => N::Back,
        0x1008_ff27 => N::Forward,
        0x1008_ff14 | 0x1008_ff31 => N::MediaPlayPause,
        0x1008_ff15 => N::MediaStop,
        0x1008_ff17 => N::MediaNext,
        0x1008_ff16 => N::MediaPrevious,
        0x1008_ff13 => N::VolumeUp,
        0x1008_ff11 => N::VolumeDown,
        0x1008_ff12 => N::VolumeMute,
        0xfe50..=0xfe93 => N::Dead,
        // Characters: Latin-1, the keypad's, legacy character sets and Unicode.
        0x21..=0x7e
        | 0xa0..=0xff
        | 0xffaa..=0xffb9
        | 0xffbd
        | 0x100..=0x20ff
        | 0x0100_0100..=0x0110_ffff => N::Character,
        _ => N::Other,
    }
}

/// The accent that the symbol of a dead key shows.
#[cfg(any(
    all(unix, not(target_vendor = "apple"), not(target_os = "android")),
    test
))]
pub(crate) fn dead_character(sym: u32) -> Option<char> {
    const ACCENTS: [char; 13] = [
        '`', '´', '^', '~', '¯', '˘', '˙', '¨', '˚', '˝', 'ˇ', '¸', '˛',
    ];
    ACCENTS.get(sym.checked_sub(0xfe50)? as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_agree_on_a_few_keys_from_the_specifications() {
        // KEY_A, KEY_LEFTMETA, KEY_KPENTER, KEY_COMPOSE, KEY_F13.
        assert_eq!(from_evdev(30), Physical::KeyA);
        assert_eq!(from_evdev(125), Physical::MetaLeft);
        assert_eq!(from_evdev(96), Physical::NumpadEnter);
        assert_eq!(from_evdev(127), Physical::ContextMenu);
        assert_eq!(from_evdev(183), Physical::F13);
        assert_eq!(from_evdev(9999), Physical::Unidentified);
        assert_eq!(from_scan_code(0x1e, false), Physical::KeyA);
        assert_eq!(from_scan_code(0x4b, true), Physical::ArrowLeft);
        assert_eq!(from_scan_code(0x4b, false), Physical::Numpad4);
        assert_eq!(from_scan_code(0x45, false), Physical::Pause);
        assert_eq!(from_scan_code(0x45, true), Physical::NumLock);
        // kVK_ANSI_A, kVK_ANSI_N, kVK_Return, kVK_Delete, kVK_UpArrow, kVK_F1, kVK_ANSI_Keypad9.
        assert_eq!(from_mac(0x00), Physical::KeyA);
        assert_eq!(from_mac(0x2d), Physical::KeyN);
        assert_eq!(from_mac(0x24), Physical::Enter);
        assert_eq!(from_mac(0x33), Physical::Backspace);
        assert_eq!(from_mac(0x7e), Physical::ArrowUp);
        assert_eq!(from_mac(0x7a), Physical::F1);
        assert_eq!(from_mac(0x5c), Physical::Numpad9);
        assert_eq!(from_mac(0x74), Physical::PageUp);
        assert_eq!(from_mac(500), Physical::Unidentified);
        assert_eq!(from_usage(0x04), Physical::KeyA);
        assert_eq!(from_usage(0xf0), Physical::Unidentified);
        assert_eq!(from_usage(-1), Physical::Unidentified);
    }

    #[test]
    fn no_platform_has_two_codes_for_a_typing_key() {
        let unique = |mut keys: Vec<Physical>| {
            keys.retain(|k| *k != Physical::Unidentified);
            let n = keys.len();
            keys.sort_by_key(|k| *k as u8);
            keys.dedup();
            assert_eq!(keys.len(), n);
            keys
        };
        let evdev = unique((0..256).map(from_evdev).collect());
        let mac = unique((0..256).map(from_mac).collect());
        for key in (0x04..=0x52)
            .filter(|c| ![0x32, 0x46, 0x47, 0x48].contains(c))
            .map(Physical::from_code)
        {
            assert!(evdev.contains(&key), "evdev has no {key:?}");
            assert!(mac.contains(&key), "macOS has no {key:?}");
        }
    }

    #[test]
    fn shortcuts_work_in_every_layout() {
        assert_eq!(base_character("S", Physical::KeyS), "s");
        // French layouts have "a" where "q" is on a US keyboard: the character counts.
        assert_eq!(base_character("a", Physical::KeyQ), "a");
        assert_eq!(base_character("с", Physical::KeyC), "c");
        assert_eq!(base_character("ß", Physical::Minus), "ß");
        assert_eq!(base_character("é", Physical::Digit2), "é");
        assert_eq!(base_character("", Physical::KeyZ), "z");
        assert_eq!(base_character("ั", Physical::Numpad0), "0");
        assert_eq!(base_character("ั", Physical::IntlBackslash), "ั");
        // Where only Shift is known.
        assert_eq!(base_without_shift("Ä", true, Physical::Quote), "ä");
        assert_eq!(base_without_shift("С", true, Physical::KeyC), "c");
        assert_eq!(base_without_shift(">", true, Physical::Period), ".");
        assert_eq!(base_without_shift(">", false, Physical::IntlBackslash), ">");
    }

    #[test]
    fn key_symbols() {
        assert_eq!(named_from_keysym(0xffc9), NamedKey::F12);
        assert_eq!(named_from_keysym(0x61), NamedKey::Character);
        assert_eq!(named_from_keysym(0x0100_20ac), NamedKey::Character);
        assert_eq!(named_from_keysym(0xfe51), NamedKey::Dead);
        assert_eq!(named_from_keysym(0xff97), NamedKey::Up);
        assert_eq!(dead_character(0xfe51), Some('´'));
        assert_eq!(dead_character(0xfe5c), Some('˛'));
        assert_eq!(dead_character(0xfe5d), None);
        assert_eq!(dead_character(0x61), None);
        assert_eq!(named_from_physical(Physical::F24), Some(NamedKey::F24));
        assert_eq!(named_from_physical(Physical::KeyA), None);
    }
}
