//! Windows: `ISpVoice` of SAPI, which plays what it says. The bindings have no interfaces for it, so the tables are here, as far as they are needed.
//!
//! The newer voices, which people add with a language, are in a list of their own. Many languages are only there. They speak here too.

use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::S_OK;
use windows_sys::Win32::Globalization::LCIDToLocaleName;
use windows_sys::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

use crate::{PAUSE, Spoken, Stop, tags};

const VOICE: GUID = GUID::from_u128(0x96749377_3391_11d2_9ee3_00c04f797396);
const VOICE_ID: GUID = GUID::from_u128(0x6c44df74_72b9_4992_a1ec_ef996e0422d4);
const CATEGORY: GUID = GUID::from_u128(0xa910187f_0c7a_45ac_92cc_59edafb77b53);
const CATEGORY_ID: GUID = GUID::from_u128(0x2d3d3845_39af_4850_bbf9_40b49780011d);

/// Where the system lists voices, the newer ones first.
const LISTS: [&str; 2] = [
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech_OneCore\Voices",
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices",
];

/// `speak` comes back at once.
const ASYNC: u32 = 1;
/// What was to be said is forgotten.
const PURGE: u32 = 2;
/// `<` in a text is what it is.
const IS_NOT_XML: u32 = 16;

/// A method that isn't used, but has its place in the table.
type Unused = *const c_void;

/// An interface whose object belongs to us. `V` is the table of its methods, and begins with those of `IUnknown`.
struct Com<V: 'static>(*mut &'static V);

impl<V> Com<V> {
    /// Takes over an object that a function has written to a pointer.
    ///
    /// # Safety
    /// If the result is a success, the pointer must be null or an object that has these methods.
    unsafe fn from(result: HRESULT, object: *mut c_void) -> Option<Self> {
        // Not `then_some`: that would drop what must not exist.
        (result >= 0 && !object.is_null()).then(|| Self(object.cast()))
    }

    /// Makes an object of a class.
    ///
    /// # Safety
    /// `V` must be the table of `interface`, and COM be ready on this thread.
    unsafe fn new(class: &GUID, interface: &GUID) -> Option<Self> {
        let mut object = null_mut();
        // SAFETY: the pointers are valid, and the caller promises the rest.
        unsafe {
            let result = CoCreateInstance(class, null_mut(), CLSCTX_ALL, interface, &mut object);
            Self::from(result, object)
        }
    }

    fn this(&self) -> *mut c_void {
        self.0.cast()
    }
}

impl<V> Deref for Com<V> {
    type Target = V;

    fn deref(&self) -> &V {
        // SAFETY: an object begins with the pointer to its methods, and lives until `drop`.
        unsafe { *self.0 }
    }
}

impl<V> Drop for Com<V> {
    fn drop(&mut self) {
        // SAFETY: every table begins with the methods of `IUnknown`, and the reference is ours.
        unsafe {
            let base: &IUnknown_Vtbl = &**self.0.cast::<&IUnknown_Vtbl>();
            (base.Release)(self.this());
        }
    }
}

type This = *mut c_void;

/// `ISpDataKey`, with which tokens and categories begin.
#[repr(C)]
#[allow(dead_code, reason = "all methods have their place")]
struct Key {
    base: IUnknown_Vtbl,
    set: [Unused; 3],
    text: unsafe extern "system" fn(This, *const u16, *mut *mut u16) -> HRESULT,
    numbers: [Unused; 2],
    open: unsafe extern "system" fn(This, *const u16, *mut *mut c_void) -> HRESULT,
    others: [Unused; 5],
}

/// The beginning of `ISpObjectToken`, which is a voice here.
#[repr(C)]
#[allow(dead_code, reason = "all methods have their place")]
struct Token {
    key: Key,
    set_id: Unused,
    id: unsafe extern "system" fn(This, *mut *mut u16) -> HRESULT,
}

/// `ISpObjectTokenCategory`
#[repr(C)]
#[allow(dead_code, reason = "all methods have their place")]
struct Category {
    key: Key,
    set_id: unsafe extern "system" fn(This, *const u16, i32) -> HRESULT,
    ids: [Unused; 2],
    all: unsafe extern "system" fn(This, *const u16, *const u16, *mut *mut c_void) -> HRESULT,
    choose: Unused,
    chosen: unsafe extern "system" fn(This, *mut *mut u16) -> HRESULT,
}

/// `IEnumSpObjectTokens`
#[repr(C)]
#[allow(dead_code, reason = "all methods have their place")]
struct Tokens {
    base: IUnknown_Vtbl,
    others: [Unused; 4],
    item: unsafe extern "system" fn(This, u32, *mut *mut c_void) -> HRESULT,
    count: unsafe extern "system" fn(This, *mut u32) -> HRESULT,
}

/// `ISpVoice`
#[repr(C)]
#[allow(dead_code, reason = "all methods have their place")]
struct Speaker {
    base: IUnknown_Vtbl,
    /// Those of `ISpNotifySource` and `ISpEventSource`.
    events: [Unused; 10],
    others: [Unused; 5],
    set_voice: unsafe extern "system" fn(This, *mut c_void) -> HRESULT,
    voice: unsafe extern "system" fn(This, *mut *mut c_void) -> HRESULT,
    speak: unsafe extern "system" fn(This, *const u16, u32, *mut u32) -> HRESULT,
    stream: Unused,
    status: unsafe extern "system" fn(This, *mut Status, *mut *mut u16) -> HRESULT,
    more: [Unused; 9],
    wait: unsafe extern "system" fn(This, u32) -> HRESULT,
}

/// The beginning of `SPVOICESTATUS`, and room for all of it.
#[repr(C)]
#[derive(Default)]
#[allow(dead_code, reason = "the system writes it")]
struct Status {
    current: u32,
    last: u32,
    result: HRESULT,
    rest: [u32; 13],
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Takes over a text that a function has written to a pointer.
///
/// # Safety
/// If the result is a success, the pointer must be null or a text that ends with a 0 and belongs to us.
unsafe fn text_from(result: HRESULT, text: *mut u16) -> Option<String> {
    if result < 0 || text.is_null() {
        return None;
    }
    // SAFETY: the caller promises it.
    unsafe {
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        let own = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        CoTaskMemFree(text.cast());
        Some(own)
    }
}

/// The languages in what a voice says about itself, such as `en-US` for `409;9`.
///
/// The number without a region, 9, says less: Croatian and Serbian have the same.
fn languages_in(text: &str) -> Vec<String> {
    let numbers = text.split(';');
    numbers
        .filter_map(|number| u32::from_str_radix(number.trim(), 16).ok())
        .filter(|number| number & 0x3ff != 0 && number >> 10 != 0)
        .filter_map(|number| {
            let mut name = [0; 85];
            // SAFETY: there is as much room as the function is told.
            let length = unsafe { LCIDToLocaleName(number, name.as_mut_ptr(), 85, 0) };
            // The 0 at the end counts.
            let length = usize::try_from(length).ok()?.checked_sub(1)?;
            Some(String::from_utf16_lossy(&name[..length]))
        })
        .collect()
}

fn languages_of(voice: &Com<Token>) -> Vec<String> {
    // SAFETY: the object lives, the names end with a 0, and the text belongs to us.
    let text = unsafe {
        let mut key = null_mut();
        let result = (voice.key.open)(voice.this(), wide("Attributes").as_ptr(), &mut key);
        Com::<Key>::from(result, key).and_then(|key| {
            let mut text = null_mut();
            let result = (key.text)(key.this(), wide("Language").as_ptr(), &mut text);
            text_from(result, text)
        })
    };
    languages_in(&text.unwrap_or_default())
}

/// The voices of a list. The one that the person has chosen there comes first.
fn voices(list: &str) -> Option<Vec<Com<Token>>> {
    // SAFETY: the tables are those of the interfaces, the names end with a 0, and the texts belong to us.
    unsafe {
        let category = Com::<Category>::new(&CATEGORY, &CATEGORY_ID)?;
        if (category.set_id)(category.this(), wide(list).as_ptr(), 0) < 0 {
            return None;
        }
        let mut tokens = null_mut();
        let result = (category.all)(category.this(), null(), null(), &mut tokens);
        let tokens = Com::<Tokens>::from(result, tokens)?;
        let mut count = 0;
        (tokens.count)(tokens.this(), &mut count);
        let mut voices: Vec<Com<Token>> = Vec::new();
        for at in 0..count {
            let mut token = null_mut();
            let result = (tokens.item)(tokens.this(), at, &mut token);
            voices.extend(Com::from(result, token));
        }
        let mut chosen = null_mut();
        let result = (category.chosen)(category.this(), &mut chosen);
        if let Some(chosen) = text_from(result, chosen) {
            voices.sort_by_cached_key(|voice| {
                let mut id = null_mut();
                let result = (voice.id)(voice.this(), &mut id);
                !text_from(result, id).is_some_and(|id| id.eq_ignore_ascii_case(&chosen))
            });
        }
        Some(voices)
    }
}

/// COM on this thread, until it is dropped.
struct Ready;

impl Ready {
    fn new() -> Option<Self> {
        // SAFETY: the thread is ours, and nothing else has done it.
        (unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) } >= 0).then_some(Self)
    }
}

impl Drop for Ready {
    fn drop(&mut self) {
        // SAFETY: all objects of this thread are gone by now: they were made after this.
        unsafe { CoUninitialize() };
    }
}

pub(crate) fn speak(text: &str, language: &str, stop: &Stop) -> Spoken {
    let Some(_ready) = Ready::new() else {
        return Spoken::Unsupported;
    };
    // SAFETY: the table is that of the interface.
    let Some(speaker) = (unsafe { Com::<Speaker>::new(&VOICE, &VOICE_ID) }) else {
        return Spoken::Unsupported;
    };
    let all: Vec<_> = LISTS.into_iter().filter_map(voices).flatten().collect();
    if all.is_empty() {
        return Spoken::Unsupported;
    }
    let mut known = Vec::new();
    for voice in &all {
        known.extend(languages_of(voice).into_iter().map(|tag| (voice, tag)));
    }
    let text = wide(text);
    let mut otherwise = Spoken::NoVoice;
    loop {
        let Some(at) = tags::best(language, known.iter().map(|(_, tag)| tag.as_str())) else {
            return otherwise;
        };
        let (voice, _) = known.remove(at);
        // SAFETY: the objects live, and the text until the voice has copied it, which it does before it comes back.
        let speaks = unsafe {
            (speaker.set_voice)(speaker.this(), voice.this()) >= 0
                && (speaker.speak)(
                    speaker.this(),
                    text.as_ptr(),
                    ASYNC | IS_NOT_XML,
                    null_mut(),
                ) >= 0
        };
        if speaks {
            break;
        }
        // A voice can be in a list and not work. Another one of the language may.
        otherwise = Spoken::Failed;
    }
    // SAFETY: the object lives, and there is room for its status.
    unsafe {
        loop {
            match (speaker.wait)(speaker.this(), PAUSE.as_millis() as u32) {
                S_OK => break,
                problem if problem < 0 => return Spoken::Failed,
                _ => {}
            }
            if stop.is_set() {
                (speaker.speak)(speaker.this(), null(), ASYNC | PURGE, null_mut());
                return Spoken::Done;
            }
        }
        let mut status = Status::default();
        (speaker.status)(speaker.this(), &mut status, null_mut());
        // Such as without a loudspeaker.
        if status.result < 0 {
            return Spoken::Failed;
        }
    }
    Spoken::Done
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn languages_have_names() {
        assert_eq!(languages_in("409;9"), ["en-US"]);
        assert_eq!(languages_in("C07"), ["de-AT"]);
        assert_eq!(languages_in("809; 40c"), ["en-GB", "fr-FR"]);
        assert!(languages_in("1000;0;;x").is_empty());
        // Both have the number 1a without their region.
        assert_eq!(languages_in("41a;1a"), ["hr-HR"]);
        assert_eq!(tags::best("hr", ["sr-Latn-RS"].into_iter()), None);
    }

    /// Which voices there are is different on every computer. This writes their languages into the log, past what `cargo test` keeps to itself.
    #[test]
    fn the_voices_of_this_computer_are_listed() {
        let _ready = Ready::new().expect("COM");
        // SAFETY: the table is that of the interface.
        let speaker = unsafe { Com::<Speaker>::new(&VOICE, &VOICE_ID) };
        for list in LISTS {
            let mut line = format!("voices in {list}:");
            for voice in voices(list).unwrap_or_default() {
                // SAFETY: the objects live.
                let is_taken = speaker.as_ref().is_some_and(|speaker| unsafe {
                    (speaker.set_voice)(speaker.this(), voice.this()) >= 0
                });
                line += &format!(" {:?}", languages_of(&voice));
                line += if is_taken { "" } else { " (not taken)" };
            }
            let _ = writeln!(std::io::stderr(), "{line}");
        }
    }
}
