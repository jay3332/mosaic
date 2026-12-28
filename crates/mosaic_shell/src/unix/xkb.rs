//! Keyboard layouts with libxkbcommon, for Wayland, where programs translate keys themselves.

use std::ffi::{CStr, c_char, c_int, c_void};

use super::dl::library;
use crate::key::dead_character;

library! {
    /// libxkbcommon.
    Library [c"libxkbcommon.so.0", c"libxkbcommon.so"] {
        fn xkb_context_new(c_int) -> *mut c_void;
        fn xkb_context_unref(*mut c_void);
        fn xkb_context_set_log_level(*mut c_void, c_int);
        fn xkb_keymap_new_from_buffer(*mut c_void, *const c_char, usize, c_int, c_int) -> *mut c_void;
        fn xkb_keymap_unref(*mut c_void);
        fn xkb_keymap_key_repeats(*mut c_void, u32) -> c_int;
        fn xkb_keymap_key_get_syms_by_level(*mut c_void, u32, u32, u32, *mut *const u32) -> c_int;
        fn xkb_state_new(*mut c_void) -> *mut c_void;
        fn xkb_state_unref(*mut c_void);
        fn xkb_state_update_mask(*mut c_void, u32, u32, u32, u32, u32, u32) -> c_int;
        fn xkb_state_key_get_one_sym(*mut c_void, u32) -> u32;
        fn xkb_state_key_get_layout(*mut c_void, u32) -> u32;
        fn xkb_state_mod_name_is_active(*mut c_void, *const c_char, c_int) -> c_int;
        fn xkb_keysym_to_utf32(u32) -> u32;
        fn xkb_compose_table_new_from_locale(*mut c_void, *const c_char, c_int) -> *mut c_void;
        fn xkb_compose_table_unref(*mut c_void);
        fn xkb_compose_state_new(*mut c_void, c_int) -> *mut c_void;
        fn xkb_compose_state_unref(*mut c_void);
        fn xkb_compose_state_feed(*mut c_void, u32) -> c_int;
        fn xkb_compose_state_get_status(*mut c_void) -> c_int;
        fn xkb_compose_state_get_utf8(*mut c_void, *mut c_char, usize) -> c_int;
        fn xkb_compose_state_reset(*mut c_void);
    }
}

/// What pressing a key adds to a sequence of accents.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Composed {
    /// Nothing: the key stands for itself.
    No,
    /// The sequence goes on.
    Pending,
    /// The key completed it, with this text.
    Text(String),
    /// The key doesn't fit, and the sequence is over.
    Cancelled,
}

/// The current layout and which modifiers are on.
pub(super) struct Keyboard {
    x: Library,
    context: *mut c_void,
    keymap: *mut c_void,
    state: *mut c_void,
    /// Rules for accents. They take a while to load, so that waits for the first accent.
    compose: Option<*mut c_void>,
    /// The accents so far, to show.
    pub(super) pending: String,
}

impl Keyboard {
    pub(super) fn load() -> Option<Self> {
        let x = Library::load()?;
        // SAFETY: 0 means no flags.
        let context = unsafe { (x.xkb_context_new)(0) };
        if context.is_null() {
            return None;
        }
        // It writes to standard error, even that a language has no rules for accents.
        const CRITICAL: c_int = 10;
        // SAFETY: a new context.
        unsafe { (x.xkb_context_set_log_level)(context, CRITICAL) };
        Some(Self {
            x,
            context,
            keymap: std::ptr::null_mut(),
            state: std::ptr::null_mut(),
            compose: None,
            pending: String::new(),
        })
    }

    /// Changes the layout to one in the text form that servers send.
    pub(super) fn set_layout(&mut self, text: &[u8]) {
        const TEXT_V1: c_int = 1;
        // The terminating zero isn't part of it.
        let len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
        // SAFETY: the length is that of the text, and results are checked. The old objects aren't used again.
        unsafe {
            let keymap = (self.x.xkb_keymap_new_from_buffer)(
                self.context,
                text.as_ptr().cast(),
                len,
                TEXT_V1,
                0,
            );
            if keymap.is_null() {
                return;
            }
            self.free();
            self.keymap = keymap;
            self.state = (self.x.xkb_state_new)(keymap);
        }
    }

    fn free(&mut self) {
        // SAFETY: both are null or valid, and unreferencing null does nothing.
        unsafe {
            (self.x.xkb_state_unref)(self.state);
            (self.x.xkb_keymap_unref)(self.keymap);
        }
        self.state = std::ptr::null_mut();
        self.keymap = std::ptr::null_mut();
    }

    pub(super) fn set_modifiers(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        if !self.state.is_null() {
            // SAFETY: the state is valid.
            unsafe {
                (self.x.xkb_state_update_mask)(self.state, depressed, latched, locked, 0, 0, group)
            };
        }
    }

    pub(super) fn is_active(&self, modifier: &CStr) -> bool {
        const EFFECTIVE: c_int = 1 << 3;
        // SAFETY: the state is valid.
        !self.state.is_null()
            && unsafe {
                (self.x.xkb_state_mod_name_is_active)(self.state, modifier.as_ptr(), EFFECTIVE)
            } > 0
    }

    /// The symbol on a key with the current Shift and AltGr. Codes are those of Linux.
    pub(super) fn symbol(&self, code: u32) -> u32 {
        if self.state.is_null() {
            return 0;
        }
        // SAFETY: the state is valid. X11 and xkbcommon count from 8.
        unsafe { (self.x.xkb_state_key_get_one_sym)(self.state, code + 8) }
    }

    /// The symbol on a key without any other key, or 0.
    pub(super) fn plain_symbol(&self, code: u32) -> u32 {
        if self.state.is_null() {
            return 0;
        }
        let (key, mut symbols) = (code + 8, std::ptr::null());
        // SAFETY: the state and its keymap are valid. The symbols belong to the keymap, and there are as many as it says. For a
        // key without a layout, there are none.
        unsafe {
            let layout = (self.x.xkb_state_key_get_layout)(self.state, key);
            let count = (self.x.xkb_keymap_key_get_syms_by_level)(
                self.keymap,
                key,
                layout,
                0,
                &raw mut symbols,
            );
            if count == 1 { *symbols } else { 0 }
        }
    }

    pub(super) fn repeats(&self, code: u32) -> bool {
        // SAFETY: the keymap is valid.
        !self.keymap.is_null()
            && unsafe { (self.x.xkb_keymap_key_repeats)(self.keymap, code + 8) } != 0
    }

    /// The character a symbol stands for.
    pub(super) fn character(&self, symbol: u32) -> Option<char> {
        // SAFETY: a pure function of a number.
        let code = unsafe { (self.x.xkb_keysym_to_utf32)(symbol) };
        char::from_u32(code).filter(|c| code != 0 && !c.is_control())
    }

    /// Adds a key press to a sequence of accents.
    pub(super) fn compose(&mut self, symbol: u32) -> Composed {
        const COMPOSING: c_int = 1;
        const COMPOSED: c_int = 2;
        const CANCELLED: c_int = 3;
        let starts = matches!(symbol, 0xfe50..=0xfe93 | 0xff20);
        if self.compose.is_none() {
            if !starts {
                return Composed::No;
            }
            self.compose = Some(self.load_rules());
        }
        let Some(state) = self.compose.filter(|s| !s.is_null()) else {
            return Composed::No;
        };
        // SAFETY: the state is valid, and the text is written to a buffer with that many bytes.
        unsafe {
            const IGNORED: c_int = 0;
            if (self.x.xkb_compose_state_feed)(state, symbol) == IGNORED {
                return Composed::No;
            }
            match (self.x.xkb_compose_state_get_status)(state) {
                COMPOSING => {
                    self.pending
                        .extend(dead_character(symbol).or_else(|| self.character(symbol)));
                    Composed::Pending
                }
                COMPOSED => {
                    let mut text = [0u8; 256];
                    let n = (self.x.xkb_compose_state_get_utf8)(
                        state,
                        text.as_mut_ptr().cast(),
                        text.len(),
                    );
                    let n = (n.max(0) as usize).min(text.len() - 1);
                    self.reset();
                    Composed::Text(String::from_utf8_lossy(&text[..n]).into_owned())
                }
                CANCELLED => {
                    self.reset();
                    Composed::Cancelled
                }
                _ => Composed::No,
            }
        }
    }

    /// Forgets accents that were typed.
    pub(super) fn reset(&mut self) {
        self.pending.clear();
        if let Some(state) = self.compose.filter(|s| !s.is_null()) {
            // SAFETY: the state is valid.
            unsafe { (self.x.xkb_compose_state_reset)(state) };
        }
    }

    fn load_rules(&self) -> *mut c_void {
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .into_iter()
            .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()));
        // "C" has no rules, and every desktop has those of American English.
        let candidates = [locale.unwrap_or_default(), "en_US.UTF-8".into()];
        for locale in candidates {
            let Ok(locale) = std::ffi::CString::new(locale) else {
                continue;
            };
            // SAFETY: the context is valid and the locale a C string. The state keeps the table.
            unsafe {
                let table =
                    (self.x.xkb_compose_table_new_from_locale)(self.context, locale.as_ptr(), 0);
                if !table.is_null() {
                    let state = (self.x.xkb_compose_state_new)(table, 0);
                    (self.x.xkb_compose_table_unref)(table);
                    return state;
                }
            }
        }
        std::ptr::null_mut()
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        self.free();
        // SAFETY: both are valid, or the state is null, and nobody uses them after this.
        unsafe {
            if let Some(state) = self.compose {
                (self.x.xkb_compose_state_unref)(state);
            }
            (self.x.xkb_context_unref)(self.context);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::left_out::left_out;

    #[test]
    fn accents_and_letters_are_composed() {
        let Some(mut k) = Keyboard::load() else {
            left_out("libxkbcommon is not installed");
            return;
        };
        assert_eq!(k.compose(0x65), Composed::No);
        if k.compose(0xfe51) == Composed::No {
            left_out("there are no compose rules for any locale");
            return;
        }
        assert_eq!(k.pending, "´");
        assert_eq!(k.compose(0x65), Composed::Text("é".into()));
        assert_eq!(k.pending, "");
        assert_eq!(k.compose(0xfe51), Composed::Pending);
        assert_eq!(k.compose(0x71), Composed::Cancelled);
        assert_eq!(k.compose(0x71), Composed::No);
    }

    /// A seat that goes, as with a remote desktop, takes its keyboard with it.
    #[test]
    #[cfg(target_os = "linux")]
    fn keyboards_leave_nothing_behind() {
        let used = || {
            let sizes = std::fs::read_to_string("/proc/self/statm").unwrap();
            let pages: usize = sizes.split(' ').nth(1).unwrap().parse().unwrap();
            pages * 4096
        };
        let mut before = 0;
        for i in 0..300 {
            let Some(mut k) = Keyboard::load() else {
                left_out("libxkbcommon is not installed");
                return;
            };
            k.compose(0xfe51);
            if i == 10 {
                before = used();
            }
        }
        let grown = used().saturating_sub(before);
        assert!(grown < 10_000_000, "{grown} bytes");
    }
}
