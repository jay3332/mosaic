//! What the user prefers.

use std::ptr::null_mut;

use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SPI_GETWHEELSCROLLCHARS,
    SPI_GETWHEELSCROLLLINES, SystemParametersInfoW,
};

use super::{from_wide, wide};
use crate::event::Appearance;

pub(super) fn appearance() -> Appearance {
    Appearance {
        dark: is_dark(),
        reduced_motion: parameter::<i32>(SPI_GETCLIENTAREAANIMATION) == Some(0),
        high_contrast: has_high_contrast(),
        language: language().unwrap_or_else(|| "en".into()),
        // TODO: `accent`, from `AccentColor` in `Software\Microsoft\Windows\DWM`, and `text_scale`, from `TextScaleFactor` in
        // `Software\Microsoft\Accessibility`.
        ..Appearance::default()
    }
}

/// How far a notch of the wheel scrolls: lines, and characters sideways. -1 means a page.
pub(super) fn wheel_speed(sideways: bool) -> i32 {
    let which = if sideways {
        SPI_GETWHEELSCROLLCHARS
    } else {
        SPI_GETWHEELSCROLLLINES
    };
    parameter(which).unwrap_or(3)
}

/// Reads one of the system's parameters that is a number.
fn parameter<T: Default>(which: u32) -> Option<T> {
    const { assert!(size_of::<T>() == 4) };
    let mut value = T::default();
    // SAFETY: all that are asked for write 4 bytes.
    let ok = unsafe { SystemParametersInfoW(which, 0, (&raw mut value).cast(), 0) };
    (ok != 0).then_some(value)
}

fn has_high_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size,
        dwFlags: 0,
        lpszDefaultScheme: null_mut(),
    };
    // SAFETY: the structure says its size.
    let ok =
        unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&raw mut contrast).cast(), 0) };
    ok != 0 && contrast.dwFlags & HCF_HIGHCONTRASTON != 0
}

fn is_dark() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("AppsUseLightTheme");
    let (mut light, mut size) = (1u32, 4u32);
    // SAFETY: strings that end with zero, and room for the number.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut light).cast(),
            &raw mut size,
        )
    };
    result == 0 && light == 0
}

pub(super) fn language() -> Option<String> {
    let (mut count, mut len) = (0, 0);
    // SAFETY: first asks for the length, then gives as much room.
    let list = unsafe {
        GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &raw mut count, null_mut(), &raw mut len);
        let mut list = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &raw mut count,
            list.as_mut_ptr(),
            &raw mut len,
        ) == 0
        {
            return None;
        }
        list
    };
    Some(from_wide(&list)).filter(|l| !l.is_empty())
}
