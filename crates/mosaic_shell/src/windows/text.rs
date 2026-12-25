//! Input methods, and the on-screen keyboard of tablets.

use std::ops::Range;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::UI::Input::Ime::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::com::keyboard as touch_keyboard;
use super::window::Window;
use crate::event::{Event, Ime};
use crate::options::{Purpose, TextInput};

/// Keeps keys away from input methods, until there is a field.
pub(super) fn disable(window: HWND) {
    // SAFETY: the window exists, and no context is allowed.
    unsafe { ImmAssociateContextEx(window, null_mut(), 0) };
}

impl Window {
    pub(super) fn set_text_input(&self, input: Option<TextInput>) {
        // Passwords go into the field as they are typed.
        let composes = |input: &Option<TextInput>| {
            input
                .as_ref()
                .is_some_and(|i| i.purpose != Purpose::Password)
        };
        let new = composes(&input);
        let there = input.is_some();
        let old = self.text_input.replace(input);
        // The calls below come back with messages, so nothing may be borrowed.
        if new != composes(&old) {
            if self.composing.get() {
                self.cancel();
            }
            if new {
                // SAFETY: the window exists.
                unsafe { ImmAssociateContextEx(self.handle, null_mut(), IACE_DEFAULT) };
            } else {
                disable(self.handle);
            }
        }
        if new {
            self.place_candidates();
        }
        if there != old.is_some() && (self.touched.get() || !there) {
            touch_keyboard(self.handle, there);
        }
    }

    /// Ends a composition without a result.
    fn cancel(&self) {
        with_context(self.handle, |context| {
            // SAFETY: the context is valid.
            unsafe { ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0) };
        });
    }

    /// Tells the input method where the caret is.
    fn place_candidates(&self) {
        let Some(caret) = self.text_input.borrow().as_ref().map(|i| i.caret) else {
            return;
        };
        let scale = self.metrics.get().scale;
        let px = |v: f32| (v * scale).round() as i32;
        let area = RECT {
            left: px(caret.x),
            top: px(caret.y),
            right: px(caret.x + caret.width).max(px(caret.x) + 1),
            bottom: px(caret.y + caret.height),
        };
        let start = POINT {
            x: area.left,
            y: area.top,
        };
        with_context(self.handle, |context| {
            let candidates = CANDIDATEFORM {
                dwIndex: 0,
                dwStyle: CFS_EXCLUDE,
                ptCurrentPos: start,
                rcArea: area,
            };
            let composition = COMPOSITIONFORM {
                dwStyle: CFS_POINT,
                ptCurrentPos: start,
                rcArea: area,
            };
            // SAFETY: the context and the structures are valid.
            unsafe {
                ImmSetCompositionWindow(context, &raw const composition);
                ImmSetCandidateWindow(context, &raw const candidates);
            }
        });
    }

    /// The composition changed, or has a result.
    fn on_composition(&self, what: u32) {
        let result = with_context(self.handle, |context| {
            let result = (what & GCS_RESULTSTR != 0).then(|| string(context, GCS_RESULTSTR));
            let preedit = (what & GCS_COMPSTR != 0).then(|| {
                let text = string(context, GCS_COMPSTR);
                // SAFETY: the position comes as the result.
                let cursor =
                    unsafe { ImmGetCompositionStringW(context, GCS_CURSORPOS, null_mut(), 0) };
                let part = target(&bytes(context, GCS_COMPATTR));
                let part = part.unwrap_or_else(|| {
                    let cursor = usize::try_from(cursor).unwrap_or(text.len());
                    cursor..cursor
                });
                (String::from_utf16_lossy(&text), in_bytes(&text, part))
            });
            (result, preedit)
        });
        let Some((result, preedit)) = result else {
            return;
        };
        if let Some(text) = result.filter(|t| !t.is_empty()) {
            self.composing.set(false);
            let text = String::from_utf16_lossy(&text);
            self.event(Event::Ime(Ime::Commit {
                text,
                replace: None,
            }));
        }
        match preedit {
            Some((text, cursor)) if !text.is_empty() => {
                self.composing.set(true);
                let cursor = Some(cursor);
                self.event(Event::Ime(Ime::Preedit {
                    text,
                    replace: None,
                    cursor,
                }));
            }
            // Nothing left.
            _ => self.end_composition(),
        }
    }

    fn end_composition(&self) {
        if self.composing.replace(false) {
            self.event(Event::Ime(Ime::Preedit {
                replace: None,
                text: String::new(),
                cursor: None,
            }));
        }
    }
}

/// None for messages that aren't about text input. The inner value is none when the system should have the message, too.
pub(super) fn handle(
    window: &Window,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> Option<Option<LRESULT>> {
    match message {
        WM_IME_SETCONTEXT => {
            // The program shows the composition itself.
            let l = l & !(ISC_SHOWUICOMPOSITIONWINDOW as LPARAM);
            // SAFETY: the arguments are the system's own.
            Some(Some(unsafe {
                DefWindowProcW(window.handle, message, w, l)
            }))
        }
        WM_IME_STARTCOMPOSITION => {
            window.place_candidates();
            Some(Some(0))
        }
        WM_IME_COMPOSITION => {
            window.on_composition(l as u32);
            Some(Some(0))
        }
        WM_IME_ENDCOMPOSITION => {
            window.end_composition();
            Some(Some(0))
        }
        _ => None,
    }
}

fn with_context<R>(window: HWND, f: impl FnOnce(HIMC) -> R) -> Option<R> {
    // SAFETY: the window exists, and the context is given back.
    unsafe {
        let context = ImmGetContext(window);
        if context.is_null() {
            return None;
        }
        let result = f(context);
        ImmReleaseContext(window, context);
        Some(result)
    }
}

/// A string of the composition.
fn string(context: HIMC, which: u32) -> Vec<u16> {
    let bytes = bytes(context, which);
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .collect()
}

fn bytes(context: HIMC, which: u32) -> Vec<u8> {
    // SAFETY: first asks for the length, then gives as much room.
    unsafe {
        let len = ImmGetCompositionStringW(context, which, null_mut(), 0).max(0);
        let mut data = vec![0u8; len as usize];
        let len =
            ImmGetCompositionStringW(context, which, data.as_mut_ptr().cast(), len as u32).max(0);
        data.truncate(len as usize);
        data
    }
}

/// The part that is being converted, from what the input method says about each unit of the text.
fn target(attributes: &[u8]) -> Option<Range<usize>> {
    let is_target = |&a: &u8| {
        matches!(
            u32::from(a),
            ATTR_TARGET_CONVERTED | ATTR_TARGET_NOTCONVERTED
        )
    };
    let start = attributes.iter().position(is_target)?;
    let len = attributes[start..]
        .iter()
        .take_while(|a| is_target(a))
        .count();
    Some(start..start + len)
}

/// A range of 16 bit units as one of bytes in UTF-8.
fn in_bytes(text: &[u16], range: Range<usize>) -> Range<usize> {
    let bytes = |to: usize| String::from_utf16_lossy(&text[..to.min(text.len())]).len();
    bytes(range.start)..bytes(range.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_being_converted() {
        assert_eq!(target(&[0, 0, 0]), None);
        assert_eq!(target(&[2, 1, 1, 2, 1]), Some(1..3));
        assert_eq!(target(&[3]), Some(0..1));
    }

    #[test]
    fn units_to_bytes() {
        let text: Vec<u16> = "aに😀b".encode_utf16().collect();
        assert_eq!(in_bytes(&text, 1..2), 1..4);
        assert_eq!(in_bytes(&text, 4..99), 8..9);
    }
}
