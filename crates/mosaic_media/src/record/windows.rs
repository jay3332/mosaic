//! WASAPI in shared mode, which converts what the device gives.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
    eCapture, eConsole,
};
use windows_sys::Win32::System::Com::CLSCTX_ALL;
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl};

use super::{Device, RATE, Refusal, Take};
use crate::threads;
use crate::windows::com::{Com, Unused};

const DEVICES_CLASS: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const DEVICES: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const CLIENT: GUID = GUID::from_u128(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
const READER: GUID = GUID::from_u128(0xc8adbd64_e71e_48a0_a4de_185c395cd317);

/// Samples are 32-bit floats.
const FLOAT: u16 = 3;
/// How much fits into the buffer, in units of 100 ns.
const ROOM: i64 = 2_000_000;
/// A device that gives nothing for so many milliseconds is gone.
const PATIENCE: u32 = 2000;
/// The person has switched the microphone off for programs.
const DENIED: HRESULT = 0x8007_0005_u32 as HRESULT;
/// There is none.
const NOT_FOUND: HRESULT = 0x8007_0490_u32 as HRESULT;

#[repr(C)]
#[allow(non_snake_case)]
struct IMMDeviceEnumerator {
    base: IUnknown_Vtbl,
    EnumAudioEndpoints: Unused,
    GetDefaultAudioEndpoint:
        unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IMMDevice {
    base: IUnknown_Vtbl,
    Activate: unsafe extern "system" fn(
        *mut c_void,
        *const GUID,
        u32,
        *const c_void,
        *mut *mut c_void,
    ) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IAudioClient {
    base: IUnknown_Vtbl,
    Initialize: unsafe extern "system" fn(
        *mut c_void,
        i32,
        u32,
        i64,
        i64,
        *const WAVEFORMATEX,
        *const GUID,
    ) -> HRESULT,
    GetBufferSize: Unused,
    GetStreamLatency: Unused,
    GetCurrentPadding: Unused,
    IsFormatSupported: Unused,
    GetMixFormat: Unused,
    GetDevicePeriod: Unused,
    Start: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    Stop: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    Reset: Unused,
    SetEventHandle: unsafe extern "system" fn(*mut c_void, HANDLE) -> HRESULT,
    GetService: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IAudioCaptureClient {
    base: IUnknown_Vtbl,
    GetBuffer: unsafe extern "system" fn(
        *mut c_void,
        *mut *mut u8,
        *mut u32,
        *mut u32,
        *mut u64,
        *mut u64,
    ) -> HRESULT,
    ReleaseBuffer: unsafe extern "system" fn(*mut c_void, u32) -> HRESULT,
    GetNextPacketSize: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
}

fn why(result: HRESULT) -> Refusal {
    match result {
        DENIED => Refusal::Refused,
        NOT_FOUND => Refusal::NotFound,
        _ => Refusal::Failed(format!("error {:#x}", result as u32)),
    }
}

fn check(result: HRESULT) -> Result<(), Refusal> {
    if result < 0 { Err(why(result)) } else { Ok(()) }
}

/// An event of the system.
struct Event(HANDLE);

// SAFETY: any thread may use a handle.
unsafe impl Send for Event {}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: it is ours, and nobody uses it after this.
        unsafe { CloseHandle(self.0) };
    }
}

struct Stream {
    client: Com<IAudioClient>,
    reader: Com<IAudioCaptureClient>,
    event: Event,
}

impl Stream {
    fn open() -> Result<Self, Refusal> {
        // SAFETY: all objects live, all pointers are valid, and each table belongs to its interface.
        unsafe {
            let devices = Com::<IMMDeviceEnumerator>::new(&DEVICES_CLASS, &DEVICES);
            let devices = devices.ok_or(Refusal::Unsupported)?;
            let mut device = null_mut();
            let result =
                (devices.GetDefaultAudioEndpoint)(devices.this(), eCapture, eConsole, &mut device);
            let device: Com<IMMDevice> = Com::from(result, device).ok_or_else(|| why(result))?;
            let mut client = null_mut();
            let result = (device.Activate)(device.this(), &CLIENT, CLSCTX_ALL, null(), &mut client);
            let client: Com<IAudioClient> = Com::from(result, client).ok_or_else(|| why(result))?;
            let size = size_of::<f32>() as u16;
            let format = WAVEFORMATEX {
                wFormatTag: FLOAT,
                nChannels: 1,
                nSamplesPerSec: RATE,
                nAvgBytesPerSec: RATE * u32::from(size),
                nBlockAlign: size,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            let shared = AUDCLNT_SHAREMODE_SHARED;
            check((client.Initialize)(
                client.this(),
                shared,
                flags,
                ROOM,
                0,
                &format,
                null(),
            ))?;
            let event = Event(CreateEventW(null(), 0, 0, null()));
            if event.0.is_null() {
                return Err(Refusal::Failed("no event".to_owned()));
            }
            check((client.SetEventHandle)(client.this(), event.0))?;
            let mut reader = null_mut();
            let result = (client.GetService)(client.this(), &READER, &mut reader);
            let reader = Com::from(result, reader).ok_or_else(|| why(result))?;
            check((client.Start)(client.this()))?;
            Ok(Self {
                client,
                reader,
                event,
            })
        }
    }

    /// Takes all that is there. `None` if the device is gone.
    fn read(&self, take: &mut Take) -> Option<()> {
        let reader = &self.reader;
        loop {
            let (mut place, mut count, mut flags, mut next) = (null_mut(), 0, 0, 0);
            // SAFETY: the object lives, and only this thread reads. The memory is there until it is given back, and has so many samples, aligned for
            // floats.
            unsafe {
                if (reader.GetNextPacketSize)(reader.this(), &mut next) < 0 {
                    return None;
                }
                if next == 0 {
                    return Some(());
                }
                let result = (reader.GetBuffer)(
                    reader.this(),
                    &mut place,
                    &mut count,
                    &mut flags,
                    null_mut(),
                    null_mut(),
                );
                if result < 0 {
                    return None;
                }
                if flags & AUDCLNT_BUFFERFLAGS_SILENT as u32 != 0 || place.is_null() {
                    take(&vec![0.0; count as usize]);
                } else {
                    take(std::slice::from_raw_parts(
                        place.cast::<f32>(),
                        count as usize,
                    ));
                }
                if (reader.ReleaseBuffer)(reader.this(), count) < 0 {
                    return None;
                }
            }
        }
    }

    /// Records until it shall end or the device is gone.
    fn run(&self, take: &mut Take, is_closing: &AtomicBool) {
        // SAFETY: the event lives.
        while unsafe { WaitForSingleObject(self.event.0, PATIENCE) } == WAIT_OBJECT_0
            && self.read(take).is_some()
            && !is_closing.load(Ordering::Relaxed)
        {}
        // SAFETY: the object lives.
        unsafe { (self.client.Stop)(self.client.this()) };
    }
}

struct Open {
    is_closing: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Device for Open {
    fn is_lost(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.is_closing.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn open(mut take: Take) -> Result<Box<dyn Device>, Refusal> {
    let stream = Stream::open()?;
    let is_closing = Arc::new(AtomicBool::new(false));
    let closing = Arc::clone(&is_closing);
    let run = move || stream.run(&mut take, &closing);
    let thread = threads::begin("microphone device", Box::new(run));
    let thread = thread.ok_or_else(|| Refusal::Failed("no thread".to_owned()))?;
    Ok(Box::new(Open {
        is_closing,
        thread: Some(thread),
    }))
}
