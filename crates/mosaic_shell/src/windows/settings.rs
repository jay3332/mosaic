//! What the user prefers.

use std::ptr::null_mut;

use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColor};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SPI_GETWHEELSCROLLCHARS,
    SPI_GETWHEELSCROLLLINES, SystemParametersInfoW,
};

use super::{from_wide, wide};
use crate::event::{Appearance, text_scale};

pub(super) fn appearance() -> Appearance {
    let high_contrast = has_high_contrast();
    Appearance {
        // A contrast theme has colors of its own, whatever apps should be otherwise.
        dark: if high_contrast {
            has_dark_windows()
        } else {
            is_dark()
        },
        reduced_motion: parameter::<i32>(SPI_GETCLIENTAREAANIMATION) == Some(0),
        high_contrast,
        language: language().unwrap_or_else(|| "en".into()),
        accent: accent(),
        // In percent, and not there until somebody changes it.
        text_scale: number(r"Software\Microsoft\Accessibility", "TextScaleFactor")
            .map_or(1.0, |percent| text_scale(percent as f32 / 100.0)),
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

fn has_dark_windows() -> bool {
    // SAFETY: it only gives a color, with red in the lowest byte.
    let [red, green, blue, _] = unsafe { GetSysColor(COLOR_WINDOW) }.to_le_bytes();
    u32::from(red) * 3 + u32::from(green) * 6 + u32::from(blue) < 128 * 10
}

fn is_dark() -> bool {
    let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    number(key, "AppsUseLightTheme") == Some(0)
}

fn accent() -> Option<[u8; 3]> {
    // Red is in the lowest byte, and the highest one is the opacity.
    let color = number(r"Software\Microsoft\Windows\DWM", "AccentColor")?;
    let [red, green, blue, _] = color.to_le_bytes();
    Some([red, green, blue])
}

/// Reads a number from what the registry has about the user.
fn number(key: &str, name: &str) -> Option<u32> {
    let (key, name) = (wide(key), wide(name));
    let (mut value, mut size) = (0u32, 4u32);
    // SAFETY: strings that end with zero, and room for the number.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    (result == 0).then_some(value)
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
