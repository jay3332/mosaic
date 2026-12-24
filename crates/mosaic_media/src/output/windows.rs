//! WASAPI in shared mode: the sound goes through the mixer of Windows, which asks for more with an event.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::Media::Audio::{
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_EVENTCALLBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
    eConsole, eRender,
};
use windows_sys::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree};
use windows_sys::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
    WaitForSingleObject,
};
use windows_sys::core::{GUID, HRESULT, IUnknown_Vtbl, PCWSTR, PWSTR};

use super::{Device, Fill, Moment};
use crate::play::Frame;
use crate::windows::com::{Com, Unused};
use crate::windows::wide;

const DEVICES_CLASS: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const DEVICES: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const CLIENT: GUID = GUID::from_u128(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
const WRITER: GUID = GUID::from_u128(0xf294acfc_3146_4483_a7bf_addca7c260e2);
const SESSION: GUID = GUID::from_u128(0xf4b1a599_7266_4319_a8ca_e70acb11e8cd);

/// Samples are 32-bit floats.
const FLOAT: u16 = 3;
/// How much is ahead, in units of 100 ns.
const AHEAD: i64 = 400_000;
/// A device that asks for nothing for so many milliseconds is gone.
const PATIENCE: u32 = 2000;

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
    OpenPropertyStore: Unused,
    GetId: unsafe extern "system" fn(*mut c_void, *mut PWSTR) -> HRESULT,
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
    GetBufferSize: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    GetStreamLatency: unsafe extern "system" fn(*mut c_void, *mut i64) -> HRESULT,
    GetCurrentPadding: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
    IsFormatSupported: Unused,
    GetMixFormat: unsafe extern "system" fn(*mut c_void, *mut *mut WAVEFORMATEX) -> HRESULT,
    GetDevicePeriod: Unused,
    Start: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    Stop: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    Reset: Unused,
    SetEventHandle: unsafe extern "system" fn(*mut c_void, HANDLE) -> HRESULT,
    GetService: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IAudioRenderClient {
    base: IUnknown_Vtbl,
    GetBuffer: unsafe extern "system" fn(*mut c_void, u32, *mut *mut u8) -> HRESULT,
    ReleaseBuffer: unsafe extern "system" fn(*mut c_void, u32, u32) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IAudioSessionControl {
    base: IUnknown_Vtbl,
    GetState: Unused,
    GetDisplayName: Unused,
    SetDisplayName: unsafe extern "system" fn(*mut c_void, PCWSTR, *const GUID) -> HRESULT,
}

/// The device that the person has chosen, and what tells it from others.
fn chosen(devices: &Com<IMMDeviceEnumerator>) -> Option<(Com<IMMDevice>, Vec<u16>)> {
    let mut device = null_mut();
    // SAFETY: the object lives, the pointers are valid, and the text belongs to us afterwards. It ends with a zero.
    unsafe {
        let result =
            (devices.GetDefaultAudioEndpoint)(devices.this(), eRender, eConsole, &mut device);
        let device: Com<IMMDevice> = Com::from(result, device)?;
        let mut id = null_mut();
        if (device.GetId)(device.this(), &mut id) < 0 || id.is_null() {
            return None;
        }
        let length = (0..).take_while(|i| *id.add(*i) != 0).count();
        let text = std::slice::from_raw_parts(id, length).to_vec();
        CoTaskMemFree(id.cast());
        Some((device, text))
    }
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
    writer: Com<IAudioRenderClient>,
    event: Event,
    rate: u32,
    /// How many frames there is room for.
    room: u32,
    /// How many frames it takes from the buffer to the ear.
    way: u32,
}

impl Stream {
    fn open(device: &Com<IMMDevice>, name: &str) -> Option<Self> {
        // SAFETY: all objects live, all pointers are valid, and each table belongs to its interface.
        unsafe {
            let mut client = null_mut();
            let result = (device.Activate)(device.this(), &CLIENT, CLSCTX_ALL, null(), &mut client);
            let client: Com<IAudioClient> = Com::from(result, client)?;
            let mut format = null_mut();
            if (client.GetMixFormat)(client.this(), &mut format) < 0 || format.is_null() {
                return None;
            }
            // Packed, so nothing may point into it.
            let rate = (*format).nSamplesPerSec;
            CoTaskMemFree(format.cast());
            let size = size_of::<Frame>() as u16;
            let format = WAVEFORMATEX {
                wFormatTag: FLOAT,
                nChannels: 2,
                nSamplesPerSec: rate,
                nAvgBytesPerSec: rate * u32::from(size),
                nBlockAlign: size,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            // Windows spreads the two channels over as many as there are.
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            let shared = AUDCLNT_SHAREMODE_SHARED;
            let result =
                (client.Initialize)(client.this(), shared, flags, AHEAD, 0, &format, null());
            if result < 0 {
                return None;
            }
            let event = Event(CreateEventW(null(), 0, 0, null()));
            if event.0.is_null() || (client.SetEventHandle)(client.this(), event.0) < 0 {
                return None;
            }
            let (mut room, mut way) = (0, 0);
            if (client.GetBufferSize)(client.this(), &mut room) < 0 {
                return None;
            }
            (client.GetStreamLatency)(client.this(), &mut way);
            let way = u64::try_from(way).unwrap_or(0) * u64::from(rate) / 10_000_000;
            let mut writer = null_mut();
            let result = (client.GetService)(client.this(), &WRITER, &mut writer);
            let writer = Com::from(result, writer)?;
            let mut session = null_mut();
            let result = (client.GetService)(client.this(), &SESSION, &mut session);
            if let Some(session) = Com::<IAudioSessionControl>::from(result, session) {
                (session.SetDisplayName)(session.this(), wide(name).as_ptr(), null());
            }
            Some(Self {
                client,
                writer,
                event,
                rate,
                room,
                way: way as u32,
            })
        }
    }

    /// Fills what is free. `None` if the device is gone.
    fn write(&self, fill: &mut Fill) -> Option<()> {
        let (client, writer) = (&self.client, &self.writer);
        // SAFETY: the objects live, and only this thread writes. The memory is there until it is given back, has room for so
        // many frames, and is aligned for floats.
        unsafe {
            let mut waiting = 0;
            if (client.GetCurrentPadding)(client.this(), &mut waiting) < 0 {
                return None;
            }
            let count = self.room.saturating_sub(waiting);
            if count == 0 {
                return Some(());
            }
            let mut place = null_mut();
            if (writer.GetBuffer)(writer.this(), count, &mut place) < 0 || place.is_null() {
                return None;
            }
            place.write_bytes(0, count as usize * size_of::<Frame>());
            let frames = std::slice::from_raw_parts_mut(place.cast::<Frame>(), count as usize);
            let moment = Moment {
                rate: self.rate,
                latency: waiting + self.way,
                can_wait: false,
            };
            fill(frames, moment);
            ((writer.ReleaseBuffer)(writer.this(), count, 0) >= 0).then_some(())
        }
    }

    /// Plays until it shall end or the device is gone.
    fn run(&self, fill: &mut Fill, is_closing: &AtomicBool) {
        let mut number = 0;
        // SAFETY: the name is a text with a zero at the end, and the number is valid.
        let priority =
            unsafe { AvSetMmThreadCharacteristicsW(wide("Audio").as_ptr(), &mut number) };
        // The first piece is there before anything starts, or it would begin with a gap. SAFETY: the object lives.
        if self.write(fill).is_some() && unsafe { (self.client.Start)(self.client.this()) } >= 0 {
            // SAFETY: the event lives.
            while unsafe { WaitForSingleObject(self.event.0, PATIENCE) } == WAIT_OBJECT_0
                && !is_closing.load(Ordering::Relaxed)
                && self.write(fill).is_some()
            {}
            // SAFETY: the object lives.
            unsafe { (self.client.Stop)(self.client.this()) };
        }
        if !priority.is_null() {
            // SAFETY: this is what was given for this thread.
            unsafe { AvRevertMmThreadCharacteristics(priority) };
        }
    }
}

struct Speaker {
    rate: u32,
    devices: Com<IMMDeviceEnumerator>,
    /// Which device it is.
    id: Vec<u16>,
    is_closing: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Device for Speaker {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn is_lost(&self) -> bool {
        let is_over = self.thread.as_ref().is_none_or(JoinHandle::is_finished);
        is_over || chosen(&self.devices).is_none_or(|(_, id)| id != self.id)
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.is_closing.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn open(name: &str, fill: impl FnOnce() -> Fill) -> Option<Box<dyn Device>> {
    // SAFETY: the table belongs to this interface.
    let devices = unsafe { Com::<IMMDeviceEnumerator>::new(&DEVICES_CLASS, &DEVICES) }?;
    let (device, id) = chosen(&devices)?;
    let stream = Stream::open(&device, name)?;
    let rate = stream.rate;
    let mut fill = fill();
    let is_closing = Arc::new(AtomicBool::new(false));
    let closing = Arc::clone(&is_closing);
    let thread = thread::Builder::new()
        .name("speaker".to_owned())
        .spawn(move || stream.run(&mut fill, &closing))
        .ok()?;
    Some(Box::new(Speaker {
        rate,
        devices,
        id,
        is_closing,
        thread: Some(thread),
    }))
}
