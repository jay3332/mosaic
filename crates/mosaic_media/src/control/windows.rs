//! `SystemMediaTransportControls`: what Windows shows beside the volume and on the lock screen. It belongs to a window.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{E_NOINTERFACE, HWND, S_OK};
use windows_sys::Win32::UI::Shell::SHCreateMemStream;
use windows_sys::core::{GUID, HRESULT, IInspectable_Vtbl, IUnknown_Vtbl};

use super::{Ask, Changed, Panel, Shown, Wish};
use crate::windows::com::{self, Com, Unused};

/// A text of the Windows Runtime. Null is the empty one.
type RawText = *mut c_void;

windows_link::link!("combase.dll" "system" fn RoGetActivationFactory(class: RawText, interface: *const GUID, factory: *mut *mut c_void) -> HRESULT);
windows_link::link!("combase.dll" "system" fn RoActivateInstance(class: RawText, object: *mut *mut c_void) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsCreateString(text: *const u16, length: u32, string: *mut RawText) -> HRESULT);
windows_link::link!("combase.dll" "system" fn WindowsDeleteString(string: RawText) -> HRESULT);
windows_link::link!("shcore.dll" "system" fn CreateRandomAccessStreamOverStream(stream: *mut c_void, options: u32, interface: *const GUID, random: *mut *mut c_void) -> HRESULT);

const CONTROLS: &str = "Windows.Media.SystemMediaTransportControls";
const TIMELINE: &str = "Windows.Media.SystemMediaTransportControlsTimelineProperties";
const PICTURES: &str = "Windows.Storage.Streams.RandomAccessStreamReference";

const INTEROP_ID: GUID = GUID::from_u128(0xddb0472d_c911_4a1f_86d9_dc3d71a95f5a);
const CONTROLS_ID: GUID = GUID::from_u128(0x99fa3ff4_1742_42a6_902e_087d41f965ec);
const CONTROLS2_ID: GUID = GUID::from_u128(0xea98d2f6_7f3c_4af2_a586_72889808efb1);
const MUSIC2_ID: GUID = GUID::from_u128(0x00368462_97d3_44b9_b00f_008afcefaf18);
const TIMELINE_ID: GUID = GUID::from_u128(0x5125316a_c3a2_475b_8507_93534dc88f15);
const PICTURES_ID: GUID = GUID::from_u128(0x857309dc_3fbf_4e7d_986f_ef3b1a07a964);
const STREAM_ID: GUID = GUID::from_u128(0x905a0fe1_bc53_11df_8c49_001e4fc686da);
const UNKNOWN_ID: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
/// Says that any thread may call it.
const AGILE_ID: GUID = GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90);
/// Handlers of an event with a certain sender and certain arguments. The numbers follow from the names of both.
const BUTTON_HANDLER_ID: GUID = GUID::from_u128(0x0557e996_7b23_5bae_aa81_ea0d671143a4);
const PLACE_HANDLER_ID: GUID = GUID::from_u128(0x44e34f15_bdc0_50a7_ace4_39e91fb753f1);

/// In [`IDisplayUpdater`]: music, not a video.
const MUSIC: i32 = 1;
/// How it plays.
const PLAYING: i32 = 3;
const PAUSED: i32 = 4;

type Get<T> = unsafe extern "system" fn(*mut c_void, *mut T) -> HRESULT;
type Set<T> = unsafe extern "system" fn(*mut c_void, T) -> HRESULT;
type Add = unsafe extern "system" fn(*mut c_void, *mut c_void, *mut i64) -> HRESULT;
type Do = unsafe extern "system" fn(*mut c_void) -> HRESULT;

#[repr(C)]
#[allow(non_snake_case)]
struct IControlsInterop {
    base: IInspectable_Vtbl,
    GetForWindow:
        unsafe extern "system" fn(*mut c_void, HWND, *const GUID, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IControls {
    base: IInspectable_Vtbl,
    PlaybackStatus: Unused,
    SetPlaybackStatus: Set<i32>,
    DisplayUpdater: Get<*mut c_void>,
    SoundLevel: Unused,
    IsEnabled: Unused,
    SetIsEnabled: Set<bool>,
    IsPlayEnabled: Unused,
    SetIsPlayEnabled: Set<bool>,
    IsStopEnabled: Unused,
    SetIsStopEnabled: Set<bool>,
    IsPauseEnabled: Unused,
    SetIsPauseEnabled: Set<bool>,
    IsRecordEnabled: Unused,
    SetIsRecordEnabled: Unused,
    IsFastForwardEnabled: Unused,
    SetIsFastForwardEnabled: Unused,
    IsRewindEnabled: Unused,
    SetIsRewindEnabled: Unused,
    IsPreviousEnabled: Unused,
    SetIsPreviousEnabled: Set<bool>,
    IsNextEnabled: Unused,
    SetIsNextEnabled: Set<bool>,
    IsChannelUpEnabled: Unused,
    SetIsChannelUpEnabled: Unused,
    IsChannelDownEnabled: Unused,
    SetIsChannelDownEnabled: Unused,
    ButtonPressed: Add,
    RemoveButtonPressed: Set<i64>,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IControls2 {
    base: IInspectable_Vtbl,
    AutoRepeatMode: Unused,
    SetAutoRepeatMode: Unused,
    ShuffleEnabled: Unused,
    SetShuffleEnabled: Unused,
    PlaybackRate: Unused,
    SetPlaybackRate: Set<f64>,
    UpdateTimelineProperties: Set<*mut c_void>,
    PlaybackPositionChangeRequested: Add,
    RemovePlaybackPositionChangeRequested: Set<i64>,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IDisplayUpdater {
    base: IInspectable_Vtbl,
    Type: Unused,
    SetType: Set<i32>,
    AppMediaId: Unused,
    SetAppMediaId: Unused,
    Thumbnail: Unused,
    SetThumbnail: Set<*mut c_void>,
    MusicProperties: Get<*mut c_void>,
    VideoProperties: Unused,
    ImageProperties: Unused,
    CopyFromFileAsync: Unused,
    ClearAll: Do,
    Update: Do,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IMusic {
    base: IInspectable_Vtbl,
    Title: Unused,
    SetTitle: Set<RawText>,
    AlbumArtist: Unused,
    SetAlbumArtist: Unused,
    Artist: Unused,
    SetArtist: Set<RawText>,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IMusic2 {
    base: IInspectable_Vtbl,
    AlbumTitle: Unused,
    SetAlbumTitle: Set<RawText>,
}

/// Times are in units of 100 ns.
#[repr(C)]
#[allow(non_snake_case)]
struct ITimeline {
    base: IInspectable_Vtbl,
    StartTime: Unused,
    SetStartTime: Set<i64>,
    EndTime: Unused,
    SetEndTime: Set<i64>,
    MinSeekTime: Unused,
    SetMinSeekTime: Set<i64>,
    MaxSeekTime: Unused,
    SetMaxSeekTime: Set<i64>,
    Position: Unused,
    SetPosition: Set<i64>,
}

#[repr(C)]
#[allow(non_snake_case)]
struct IPictures {
    base: IInspectable_Vtbl,
    CreateFromFile: Unused,
    CreateFromUri: Unused,
    CreateFromStream:
        unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT,
}

/// The arguments of an event, which only have one value: a button, or a place.
#[repr(C)]
#[allow(non_snake_case)]
struct IArguments<T: 'static> {
    base: IInspectable_Vtbl,
    Value: Get<T>,
}

/// A text of the Windows Runtime.
struct Text(RawText);

impl Text {
    fn new(text: &str) -> Self {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut string = null_mut();
        // SAFETY: the pointers are valid, and there are so many units. If it fails, the text stays empty, which is null.
        unsafe { WindowsCreateString(wide.as_ptr(), wide.len() as u32, &mut string) };
        Self(string)
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: it is ours.
        unsafe { WindowsDeleteString(self.0) };
    }
}

/// Gives another interface of an object.
///
/// # Safety
/// `V` must begin with the methods of `IUnknown`, and `W` be the table of `id`.
unsafe fn cast<V, W>(object: &Com<V>, id: &GUID) -> Option<Com<W>> {
    let mut other = null_mut();
    // SAFETY: the object lives, and its table begins like this. The caller promises the rest.
    unsafe {
        let base: &IUnknown_Vtbl = &**object.this().cast::<&IUnknown_Vtbl>();
        let result = (base.QueryInterface)(object.this(), id, &mut other);
        Com::from(result, other)
    }
}

/// The object of a class that makes others.
///
/// # Safety
/// `V` must be the table of `id`.
unsafe fn factory<V>(class: &str, id: &GUID) -> Option<Com<V>> {
    let mut object = null_mut();
    // SAFETY: the pointers are valid, and the caller promises the rest.
    unsafe {
        let result = RoGetActivationFactory(Text::new(class).0, id, &mut object);
        Com::from(result, object)
    }
}

/// Something that is called for an event.
#[repr(C)]
struct Handler {
    methods: &'static HandlerMethods,
    references: AtomicU32,
    id: GUID,
    ask: Ask,
}

#[repr(C)]
#[allow(non_snake_case)]
struct HandlerMethods {
    base: IUnknown_Vtbl,
    Invoke: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
}

static BUTTON_METHODS: HandlerMethods = methods(pressed);
static PLACE_METHODS: HandlerMethods = methods(moved);

const fn methods(
    invoke: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT,
) -> HandlerMethods {
    HandlerMethods {
        base: IUnknown_Vtbl {
            QueryInterface: query,
            AddRef: add,
            Release: release,
        },
        Invoke: invoke,
    }
}

impl Handler {
    fn object(methods: &'static HandlerMethods, id: GUID, ask: &Ask) -> Com<HandlerMethods> {
        let handler = Box::into_raw(Box::new(Self {
            methods,
            references: AtomicU32::new(1),
            id,
            ask: Arc::clone(ask),
        }));
        // SAFETY: it begins with its table, and its only reference is given away.
        unsafe { Com::from(S_OK, handler.cast()) }.expect("it isn't null")
    }
}

unsafe extern "system" fn query(
    this: *mut c_void,
    id: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    let same = |a: &GUID, b: &GUID| {
        (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
    };
    // SAFETY: Windows gives an object that lives, and valid pointers.
    unsafe {
        let own = (*this.cast::<Handler>()).id;
        if [UNKNOWN_ID, AGILE_ID, own]
            .iter()
            .any(|known| same(known, &*id))
        {
            add(this);
            *object = this;
            S_OK
        } else {
            *object = null_mut();
            E_NOINTERFACE
        }
    }
}

unsafe extern "system" fn add(this: *mut c_void) -> u32 {
    // SAFETY: the object lives.
    unsafe { &(*this.cast::<Handler>()).references }.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    // SAFETY: the object lives until the last reference is given back, and it was made as a box.
    unsafe {
        let left = (*this.cast::<Handler>())
            .references
            .fetch_sub(1, Ordering::AcqRel)
            - 1;
        if left == 0 {
            drop(Box::from_raw(this.cast::<Handler>()));
        }
        left
    }
}

/// The value of an event.
///
/// # Safety
/// The arguments must live, and their first own method must give this type.
unsafe fn value<T: Default + 'static>(arguments: *mut c_void) -> Option<T> {
    if arguments.is_null() {
        return None;
    }
    let mut value = T::default();
    // SAFETY: an object begins with its table, and the caller promises the rest. The events are always given as the interface
    // that has the value.
    unsafe {
        let methods: &IArguments<T> = &**arguments.cast::<&IArguments<T>>();
        ((methods.Value)(arguments, &mut value) >= 0).then_some(value)
    }
}

unsafe extern "system" fn pressed(
    this: *mut c_void,
    _: *mut c_void,
    arguments: *mut c_void,
) -> HRESULT {
    // SAFETY: Windows gives objects that live, and these arguments have the number of a button.
    let (ask, button) = unsafe { (&(*this.cast::<Handler>()).ask, value::<i32>(arguments)) };
    let wish = match button {
        Some(0) => Wish::Resume,
        Some(1) => Wish::Pause,
        Some(2) => Wish::Stop,
        Some(6) => Wish::Next,
        Some(7) => Wish::Previous,
        _ => return S_OK,
    };
    ask(wish);
    S_OK
}

unsafe extern "system" fn moved(
    this: *mut c_void,
    _: *mut c_void,
    arguments: *mut c_void,
) -> HRESULT {
    // SAFETY: Windows gives objects that live, and these arguments have a time.
    let (ask, to) = unsafe { (&(*this.cast::<Handler>()).ask, value::<i64>(arguments)) };
    if let Some(to) = to {
        let to = u64::try_from(to).unwrap_or(0);
        ask(Wish::Seek(Duration::from_nanos(to.saturating_mul(100))));
    }
    S_OK
}

fn units(time: Duration) -> i64 {
    i64::try_from(time.as_nanos() / 100).unwrap_or(i64::MAX)
}

pub(super) struct Transport {
    controls: Com<IControls>,
    /// From Windows 10 on.
    more: Option<Com<IControls2>>,
    /// The events that are asked for.
    pressed: i64,
    moved: i64,
}

impl Transport {
    pub fn new(window: *mut c_void, ask: &Ask) -> Option<Self> {
        com::enter();
        // SAFETY: each table belongs to its interface, all pointers are valid, and Windows checks the window.
        unsafe {
            let interop: Com<IControlsInterop> = factory(CONTROLS, &INTEROP_ID)?;
            let mut controls = null_mut();
            let result =
                (interop.GetForWindow)(interop.this(), window, &CONTROLS_ID, &mut controls);
            let controls: Com<IControls> = Com::from(result, controls)?;
            let more: Option<Com<IControls2>> = cast(&controls, &CONTROLS2_ID);
            let (mut pressed, mut moved) = (0, 0);
            let handler = Handler::object(&BUTTON_METHODS, BUTTON_HANDLER_ID, ask);
            (controls.ButtonPressed)(controls.this(), handler.this(), &mut pressed);
            if let Some(more) = &more {
                let handler = Handler::object(&PLACE_METHODS, PLACE_HANDLER_ID, ask);
                let add = more.PlaybackPositionChangeRequested;
                add(more.this(), handler.this(), &mut moved);
            }
            for set in [
                controls.SetIsPlayEnabled,
                controls.SetIsPauseEnabled,
                controls.SetIsStopEnabled,
            ] {
                set(controls.this(), true);
            }
            Some(Self {
                controls,
                more,
                pressed,
                moved,
            })
        }
    }

    fn updater(&self) -> Option<Com<IDisplayUpdater>> {
        let mut updater = null_mut();
        // SAFETY: the object lives, the pointer is valid, and this is the table of what it gives.
        unsafe {
            let result = (self.controls.DisplayUpdater)(self.controls.this(), &mut updater);
            Com::from(result, updater)
        }
    }

    /// Title, author, album and picture.
    fn write(&self, shown: &Shown, changed: Changed) -> Option<()> {
        let updater = self.updater()?;
        // SAFETY: the objects live, the pointers are valid, and each table belongs to its interface. Windows copies the texts.
        unsafe {
            (updater.SetType)(updater.this(), MUSIC);
            let mut music = null_mut();
            let result = (updater.MusicProperties)(updater.this(), &mut music);
            let music: Com<IMusic> = Com::from(result, music)?;
            (music.SetTitle)(music.this(), Text::new(&shown.title).0);
            (music.SetArtist)(music.this(), Text::new(&shown.by).0);
            if let Some(music) = cast::<_, IMusic2>(&music, &MUSIC2_ID) {
                (music.SetAlbumTitle)(music.this(), Text::new(&shown.album).0);
            }
            if changed.cover {
                let picture = shown.cover.as_deref().and_then(picture);
                let object = picture.as_ref().map_or(null_mut(), Com::this);
                (updater.SetThumbnail)(updater.this(), object);
            }
            (updater.Update)(updater.this());
        }
        Some(())
    }

    /// Where it is, and how fast it goes on.
    fn tell_place(&self, shown: &Shown) -> Option<()> {
        let more = self.more.as_ref()?;
        // SAFETY: the objects live, the pointers are valid, and each table belongs to its interface.
        unsafe {
            (more.SetPlaybackRate)(more.this(), shown.speed);
            let mut timeline = null_mut();
            let result = RoActivateInstance(Text::new(TIMELINE).0, &mut timeline);
            let timeline: Com<IInspectable_Vtbl> = Com::from(result, timeline)?;
            let timeline: Com<ITimeline> = cast(&timeline, &TIMELINE_ID)?;
            let end = shown.length.map_or(0, units);
            (timeline.SetStartTime)(timeline.this(), 0);
            (timeline.SetMinSeekTime)(timeline.this(), 0);
            (timeline.SetEndTime)(timeline.this(), end);
            (timeline.SetMaxSeekTime)(timeline.this(), end);
            (timeline.SetPosition)(timeline.this(), units(shown.position));
            (more.UpdateTimelineProperties)(more.this(), timeline.this());
        }
        Some(())
    }
}

/// A picture as Windows wants to read it.
fn picture(bytes: &[u8]) -> Option<Com<IUnknown_Vtbl>> {
    let length = u32::try_from(bytes.len()).ok()?;
    // SAFETY: the pointers are valid, there are so many bytes, which are copied, and each table belongs to its interface.
    unsafe {
        let stream = SHCreateMemStream(bytes.as_ptr(), length);
        let stream: Com<IUnknown_Vtbl> = Com::from(S_OK, stream)?;
        let mut random = null_mut();
        let result = CreateRandomAccessStreamOverStream(stream.this(), 0, &STREAM_ID, &mut random);
        let random: Com<IUnknown_Vtbl> = Com::from(result, random)?;
        let pictures: Com<IPictures> = factory(PICTURES, &PICTURES_ID)?;
        let mut picture = null_mut();
        let result = (pictures.CreateFromStream)(pictures.this(), random.this(), &mut picture);
        Com::from(result, picture)
    }
}

impl Panel for Transport {
    fn show(&mut self, shown: &Shown, changed: Changed) {
        let controls = &self.controls;
        let status = if shown.is_running { PLAYING } else { PAUSED };
        // SAFETY: the object lives.
        unsafe {
            (controls.SetIsEnabled)(controls.this(), true);
            (controls.SetIsNextEnabled)(controls.this(), shown.has_next);
            (controls.SetIsPreviousEnabled)(controls.this(), shown.has_previous);
            (controls.SetPlaybackStatus)(controls.this(), status);
        }
        if changed.text || changed.cover {
            self.write(shown, changed);
        }
        self.tell_place(shown);
    }

    fn hide(&mut self) {
        // SAFETY: the objects live.
        unsafe {
            if let Some(updater) = self.updater() {
                (updater.ClearAll)(updater.this());
                (updater.Update)(updater.this());
            }
            (self.controls.SetIsEnabled)(self.controls.this(), false);
        }
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        // SAFETY: the objects live, and these numbers were given for the handlers.
        unsafe {
            (self.controls.RemoveButtonPressed)(self.controls.this(), self.pressed);
            if let Some(more) = &self.more {
                (more.RemovePlaybackPositionChangeRequested)(more.this(), self.moved);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE,
    };

    use super::*;
    use crate::windows::wide;

    /// The arguments of an event, as Windows would give them.
    #[repr(C)]
    struct Arguments<T: 'static> {
        methods: &'static IArguments<T>,
        value: T,
    }

    unsafe extern "system" fn get<T: Copy + 'static>(this: *mut c_void, value: *mut T) -> HRESULT {
        // SAFETY: only the handlers below call this, with an object that lives.
        unsafe { *value = (*this.cast::<Arguments<T>>()).value };
        S_OK
    }

    /// Calls a handler as Windows does.
    fn call<T: Copy + 'static>(handler: &Com<HandlerMethods>, value: T) {
        let base: IInspectable_Vtbl = {
            // SAFETY: nobody calls these.
            unsafe { std::mem::transmute([std::ptr::dangling::<c_void>(); 6]) }
        };
        let methods = Box::leak(Box::new(IArguments {
            base,
            Value: get::<T>,
        }));
        let mut arguments = Arguments { methods, value };
        let arguments = (&raw mut arguments).cast();
        // SAFETY: all of them live.
        let result = unsafe { (handler.Invoke)(handler.this(), null_mut(), arguments) };
        assert_eq!(result, S_OK);
    }

    #[test]
    fn handlers_count_and_ask() {
        let (sender, wishes) = channel();
        let ask: Ask = Arc::new(move |wish| {
            let _ = sender.send(wish);
        });
        let buttons = Handler::object(&BUTTON_METHODS, BUTTON_HANDLER_ID, &ask);
        for button in 0..10 {
            call(&buttons, button);
        }
        let places = Handler::object(&PLACE_METHODS, PLACE_HANDLER_ID, &ask);
        call(&places, 25_000_000_i64);
        call(&places, -1_i64);
        let expected = [
            Wish::Resume,
            Wish::Pause,
            Wish::Stop,
            Wish::Next,
            Wish::Previous,
            Wish::Seek(Duration::from_millis(2500)),
            Wish::Seek(Duration::ZERO),
        ];
        assert_eq!(wishes.try_iter().collect::<Vec<_>>(), expected);

        // SAFETY: the tables are right, and the object lives.
        unsafe {
            let unknown = cast::<_, IUnknown_Vtbl>(&buttons, &UNKNOWN_ID).unwrap();
            assert_eq!(unknown.this(), buttons.this());
            assert!(cast::<_, IUnknown_Vtbl>(&buttons, &AGILE_ID).is_some());
            assert!(cast::<_, IUnknown_Vtbl>(&buttons, &PLACE_HANDLER_ID).is_none());
        }
        assert_eq!(Arc::strong_count(&ask), 3);
        drop((buttons, places));
        assert_eq!(Arc::strong_count(&ask), 1);
    }

    /// Goes through all of it. What the lock screen looks like then is for people to see.
    #[test]
    fn everything_can_be_shown_and_hidden() {
        let class = wide("STATIC");
        // SAFETY: the name is a text with a zero at the end, and nothing is allowed elsewhere.
        let window = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                null_mut(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        let ask: Ask = Arc::new(|_| {});
        // Some editions of Windows have no media.
        if let Some(mut transport) = Transport::new(window, &ask) {
            let all = Changed {
                text: true,
                cover: true,
                place: true,
            };
            let shown = Shown {
                title: "Größe".to_owned(),
                cover: Some(b"\x89PNG and more"[..].into()),
                length: Some(Duration::from_secs(100)),
                is_running: true,
                ..Shown::default()
            };
            transport.show(&shown, all);
            transport.hide();
            transport.show(&Shown::default(), all);
            eprintln!("shown, with places: {}", transport.more.is_some());
        } else {
            eprintln!("Windows gives no controls here");
        }
        // SAFETY: the window is ours.
        unsafe { DestroyWindow(window) };
        assert_eq!(Arc::strong_count(&ask), 1);
    }
}
