//! Windows: `ISpVoice` of SAPI, which plays what it says. The bindings have no interfaces for it, so the tables are here, as far as they are needed.
//!
//! The newer voices, which people add with a language, are in a list of their own. They speak here too.

use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::S_OK;
use windows_sys::Win32::Globalization::LocaleNameToLCID;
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

/// Where the system lists voices.
const LISTS: [&str; 2] = [
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech\Voices",
    r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Speech_OneCore\Voices",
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

/// `ISpObjectTokenCategory`
#[repr(C)]
#[allow(dead_code, reason = "all methods have their place")]
struct Category {
    key: Key,
    set_id: unsafe extern "system" fn(This, *const u16, i32) -> HRESULT,
    ids: [Unused; 2],
    all: unsafe extern "system" fn(This, *const u16, *const u16, *mut *mut c_void) -> HRESULT,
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

/// The language of a name such as `de-AT`, or 0.
fn number_of(language: &str) -> u32 {
    // SAFETY: the name ends with a 0.
    match unsafe { LocaleNameToLCID(wide(language).as_ptr(), 0) } {
        // It has a name, but no number.
        0x1000 => 0,
        number => number & 0xffff,
    }
}

/// The part of the number of a language that all of its regions have.
const MAIN: u32 = 0x3ff;

/// The languages of a voice: `409;9`, in hexadecimal.
fn languages_of(voice: &Com<Key>) -> Vec<u32> {
    // SAFETY: the object lives, the names end with a 0, and the text belongs to us.
    let text = unsafe {
        let mut key = null_mut();
        let result = (voice.open)(voice.this(), wide("Attributes").as_ptr(), &mut key);
        let Some(key) = Com::<Key>::from(result, key) else {
            return Vec::new();
        };
        let mut text = null_mut();
        if (key.text)(key.this(), wide("Language").as_ptr(), &mut text) < 0 || text.is_null() {
            return Vec::new();
        }
        let length = (0..).take_while(|at| *text.add(*at) != 0).count();
        let own = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        CoTaskMemFree(text.cast());
        own
    };
    let numbers = text.split(';');
    numbers
        .filter_map(|number| u32::from_str_radix(number.trim(), 16).ok())
        .collect()
}

fn voices() -> Vec<Com<Key>> {
    let mut all = Vec::new();
    for list in LISTS {
        // SAFETY: the tables are those of the interfaces, the names end with a 0, and tokens begin with the table of a key.
        unsafe {
            let Some(category) = Com::<Category>::new(&CATEGORY, &CATEGORY_ID) else {
                continue;
            };
            if (category.set_id)(category.this(), wide(list).as_ptr(), 0) < 0 {
                continue;
            }
            let mut tokens = null_mut();
            let result = (category.all)(category.this(), null(), null(), &mut tokens);
            let Some(tokens) = Com::<Tokens>::from(result, tokens) else {
                continue;
            };
            let mut count = 0;
            (tokens.count)(tokens.this(), &mut count);
            for at in 0..count {
                let mut token = null_mut();
                let result = (tokens.item)(tokens.this(), at, &mut token);
                all.extend(Com::from(result, token));
            }
        }
    }
    all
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
    let mut all = voices();
    if all.is_empty() {
        return Spoken::Unsupported;
    }
    // The one that the person has chosen comes first.
    // SAFETY: the object lives, and tokens begin with the table of a key.
    all.splice(0..0, unsafe {
        let mut own = null_mut();
        let result = (speaker.voice)(speaker.this(), &mut own);
        Com::from(result, own)
    });
    let wanted = match number_of(language) {
        0 => number_of(&tags::main_part(language)),
        number => number,
    };
    if wanted == 0 {
        return Spoken::NoVoice;
    }
    let known: Vec<_> = all.iter().map(languages_of).collect();
    let is_same = |numbers: &Vec<u32>| numbers.contains(&wanted);
    let is_near = |numbers: &Vec<u32>| numbers.iter().any(|n| n & MAIN == wanted & MAIN);
    let at = known.iter().position(is_same);
    let Some(at) = at.or_else(|| known.iter().position(is_near)) else {
        return Spoken::NoVoice;
    };
    let text = wide(text);
    // SAFETY: the objects live, and the text until the voice has copied it, which it does before it comes back.
    unsafe {
        if (speaker.set_voice)(speaker.this(), all[at].this()) < 0 {
            return Spoken::Failed;
        }
        let how = ASYNC | IS_NOT_XML;
        if (speaker.speak)(speaker.this(), text.as_ptr(), how, null_mut()) < 0 {
            return Spoken::Failed;
        }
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
    use super::number_of;

    #[test]
    fn languages_have_numbers() {
        assert_eq!(number_of("en-US"), 0x409);
        assert_eq!(number_of("de-AT") & super::MAIN, 7);
        assert_eq!(number_of("no language at all"), 0);
    }
}
