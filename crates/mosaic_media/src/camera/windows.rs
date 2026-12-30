//! Cameras of Windows, through Media Foundation. It asks nobody for a program that isn't from its store; the settings can forbid cameras for all of them.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::E_ACCESSDENIED;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

use super::{Blind, Eye, View};
use crate::decode::system::windows::pictures::{Film, Found, RATE, SIZE, pair};
use crate::decode::system::windows::{IAttributes, IReader, Library};
use crate::windows::com::{self, Com, Unused};
use crate::windows::wide;

type Any = unsafe extern "system" fn() -> isize;
type MakeFacts = unsafe extern "system" fn(*mut *mut c_void, u32) -> HRESULT;
type FindAll = unsafe extern "system" fn(*mut c_void, *mut *mut *mut c_void, *mut u32) -> HRESULT;
type MakeReader = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT;

/// `IMFActivate`
#[repr(C)]
#[allow(non_snake_case)]
struct IActivate {
    base: IAttributes,
    ActivateObject:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    after: [Unused; 2],
}

const SOURCE_TYPE: GUID = GUID::from_u128(0xc60ac5fe_252a_478f_a0ef_bc8fa5f7cad3);
const CAMERAS: GUID = GUID::from_u128(0x8ac3587a_4ae7_42d8_99e0_0a6013eef90f);
const NAME: GUID = GUID::from_u128(0x60d0e559_52f8_4fa2_bbce_acdb34a8ec01);
const SOURCE_ID: GUID = GUID::from_u128(0x279a808d_aec7_40c8_9c6b_a6b492c78a66);
/// Lets the reader change the form of pictures, whatever a camera gives.
const CONVERTS: GUID = GUID::from_u128(0x0f81da2c_b537_4672_a8b2_a681b17307a3);

/// It can't begin, which is what other programs lead to.
const CANT_START: HRESULT = 0xc00d_3704_u32.cast_signed();
const GONE: HRESULT = 0xc00d_3ea2_u32.cast_signed();
const TAKEN: HRESULT = 0xc00d_3ea3_u32.cast_signed();

fn blind(result: HRESULT) -> Blind {
    match result {
        E_ACCESSDENIED => Blind::Refused,
        CANT_START | TAKEN => Blind::Busy,
        GONE => Blind::NotFound,
        _ => Blind::Failed(format!("error {result:#x}")),
    }
}

/// The functions that only cameras need.
struct More {
    make_facts: MakeFacts,
    find_all: FindAll,
    make_reader: MakeReader,
}

fn more() -> Option<More> {
    let find = |library: &str, name: &std::ffi::CStr| {
        let library = wide(library);
        // SAFETY: the names are texts with a zero at the end, and no file is given.
        unsafe {
            let library =
                LoadLibraryExW(library.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if library.is_null() {
                return None;
            }
            GetProcAddress(library, name.as_ptr().cast())
        }
    };
    let make_facts = find("mfplat.dll", c"MFCreateAttributes")?;
    let find_all = find("mf.dll", c"MFEnumDeviceSources")?;
    let make_reader = find("mfreadwrite.dll", c"MFCreateSourceReaderFromMediaSource")?;
    // SAFETY: the libraries stay loaded, and these functions have the types that the documentation says.
    unsafe {
        Some(More {
            make_facts: std::mem::transmute::<Any, MakeFacts>(make_facts),
            find_all: std::mem::transmute::<Any, FindAll>(find_all),
            make_reader: std::mem::transmute::<Any, MakeReader>(make_reader),
        })
    }
}

/// A camera that can be opened.
struct Camera {
    object: Com<IActivate>,
    is_back: bool,
}

fn facts(more: &More) -> Result<Com<IAttributes>, HRESULT> {
    let mut facts = null_mut();
    // SAFETY: the pointer is valid, and the table belongs to what is made.
    unsafe {
        let result = (more.make_facts)(&mut facts, 1);
        Com::from(result, facts).ok_or(result)
    }
}

fn cameras(more: &More) -> Result<Vec<Camera>, HRESULT> {
    let wanted = facts(more)?;
    let (mut list, mut count) = (null_mut::<*mut c_void>(), 0);
    let mut all = Vec::new();
    // SAFETY: the pointers are valid. The list has so many objects, which belong to us now, and its memory is given back.
    unsafe {
        (wanted.SetGUID)(wanted.this(), &SOURCE_TYPE, &CAMERAS);
        let result = (more.find_all)(wanted.this(), &mut list, &mut count);
        if result < 0 {
            return Err(result);
        }
        for at in 0..count as usize {
            let Some(object) = Com::<IActivate>::from(0, *list.add(at)) else {
                continue;
            };
            let (mut name, mut length) = ([0_u16; 256], 0);
            let get = object.base.GetString;
            get(object.this(), &NAME, name.as_mut_ptr(), 256, &mut length);
            let name = String::from_utf16_lossy(&name[..(length as usize).min(256)]);
            let name = name.to_lowercase();
            let is_back = ["back", "rear"].iter().any(|way| name.contains(way));
            all.push(Camera { object, is_back });
        }
        CoTaskMemFree(list.cast());
    }
    Ok(all)
}

/// How far a form is from the one that is wanted.
fn distance(form: &Com<IAttributes>) -> u32 {
    let (width, height) = pair(form, &SIZE).unwrap_or_default();
    let (rate, per) = pair(form, &RATE).unwrap_or_default();
    let is_slow = rate < 25 * per.max(1);
    width.abs_diff(1280) + height.abs_diff(720) + if is_slow { 10_000 } else { 0 }
}

/// See [`super::watch`].
pub(super) fn watch(eye: &mut Eye, is_front: bool) -> Blind {
    com::enter();
    // It also starts Media Foundation.
    let (Some(_), Some(more)) = (Library::get(), more()) else {
        return Blind::Unsupported;
    };
    let all = match cameras(&more) {
        Ok(all) => all,
        Err(why) => return blind(why),
    };
    eye.begins(View {
        has_back: all.iter().any(|one| one.is_back),
        has_front: all.iter().any(|one| !one.is_back),
        ..View::default()
    });
    let wished = all.iter().position(|one| one.is_back != is_front);
    let Some(camera) = all.get(wished.unwrap_or(0)) else {
        return Blind::NotFound;
    };
    eye.view.is_front = !camera.is_back;
    let film = open(&more, camera).and_then(|reader| Film::new(reader, None, Some(&distance)));
    let mut film = match film {
        Ok(film) => film,
        Err(why) => return blind(why),
    };
    while !eye.is_over() {
        match film.read(&mut |_, planes| eye.look(planes, 0)) {
            Found::Picture => {}
            Found::End => return Blind::NotFound,
            Found::Failed(why) => return blind(why),
        }
    }
    Blind::NotFound
}

/// The camera closes when the reader is dropped.
fn open(more: &More, camera: &Camera) -> Result<Com<IReader>, HRESULT> {
    let converts = facts(more)?;
    let (mut source, mut reader) = (null_mut(), null_mut());
    // SAFETY: the objects live, the pointers are valid, and each table belongs to its interface.
    unsafe {
        (converts.SetUINT32)(converts.this(), &CONVERTS, 1);
        let activate = camera.object.ActivateObject;
        let result = activate(camera.object.this(), &SOURCE_ID, &mut source);
        let source: Com<IUnknown_Vtbl> = Com::from(result, source).ok_or(result)?;
        let result = (more.make_reader)(source.this(), converts.this(), &mut reader);
        Com::from(result, reader).ok_or(result)
    }
}
