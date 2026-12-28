//! One window: its life, its size, and its frames.

use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::rc::Rc;

use raw_window_handle::{Win32WindowHandle, WindowsDisplayHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
#[cfg(feature = "accessibility")]
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmEnableBlurBehindWindow, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateRectRgn, DeleteObject, EndPaint, GetDC, GetMonitorInfoW,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, PAINTSTRUCT, ReleaseDC,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::messages::procedure;
use super::pacing::Clock;
use super::surface::Surface;
use super::{drop, keyboard, last_error, text, wide};
use crate::app::{PixelFormat, Target};
#[cfg(feature = "accessibility")]
use crate::assist::{Activation, Status};
use crate::event::{Buttons, Event, WindowState};
use crate::geometry::{Damage, Metrics, Point, PxRect, Size};
use crate::options::{Cursor, Icon, Presentation, TextInput, WindowId, WindowOptions};
use crate::reactor::{self, Item};
use crate::shell::{Error, RawWindow};

const CLASS: &str = "MosaicWindow";

pub(super) struct Window {
    pub(super) id: WindowId,
    pub(super) handle: HWND,
    options: WindowOptions,
    presentation: Cell<Presentation>,
    pub(super) limits: Cell<(Option<Size>, Option<Size>)>,
    pub(super) metrics: Cell<Metrics>,
    pub(super) state: Cell<WindowState>,
    /// Style and place from before full screen.
    before_fullscreen: Cell<Option<(u32, WINDOWPLACEMENT)>>,
    /// The program knows the window, so it hears of changes.
    known: Cell<bool>,
    /// It appears with its first frame.
    pub(super) shown: Cell<bool>,
    pub(super) wants_frame: Cell<bool>,
    /// The next frame can't wait for the display.
    urgent: Cell<bool>,
    pub(super) clock: RefCell<Clock>,
    surface: RefCell<Option<Rc<Surface>>>,
    /// The size of the picture in the surface.
    content: Cell<Option<(u32, u32)>>,
    cursor: Cell<Cursor>,
    pub(super) icons: Cell<[HICON; 2]>,
    pub(super) buttons: Cell<Buttons>,
    /// Whether the mouse is over the content.
    pub(super) inside: Cell<bool>,
    pub(super) text_input: RefCell<Option<TextInput>>,
    pub(super) composing: Cell<bool>,
    /// Whether a finger or pen was used last.
    pub(super) touched: Cell<bool>,
    pub(super) drop_target: Cell<*mut drop::Target>,
    pub(super) destroyed: Cell<bool>,
    #[cfg(feature = "accessibility")]
    adapter: RefCell<Option<accesskit_windows::Adapter>>,
    #[cfg(feature = "accessibility")]
    pub(super) accessible: Rc<Cell<Status>>,
}

/// Registers the class of all windows.
pub(super) fn register() -> Result<(), Error> {
    let name = wide(CLASS);
    // SAFETY: the class is valid, and the procedure has the right type. The icon with number 1 is the program's own, if it has one.
    let atom = unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hIcon: LoadIconW(instance, std::ptr::without_provenance(1)),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: name.as_ptr(),
            // No background: whatever is seen is a frame.
            ..std::mem::zeroed()
        };
        RegisterClassExW(&raw const class)
    };
    const EXISTS: i32 = 1410;
    if atom == 0 && std::io::Error::last_os_error().raw_os_error() != Some(EXISTS) {
        return Err(last_error("no windows are possible"));
    }
    Ok(())
}

/// Whether pixels are blended with what is behind by the one way that needs no frame around the window.
fn is_layered(options: &WindowOptions) -> bool {
    options.transparent && !options.decorations && options.presentation == Presentation::Pixels
}

fn style(options: &WindowOptions) -> (u32, u32) {
    let mut style = WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
    if is_layered(options) {
        style |= WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX;
    } else {
        // Without decorations, too: the frame is taken away later, but shadow, animations and snapping stay.
        style |= WS_OVERLAPPEDWINDOW;
    }
    if !options.resizable {
        style &= !(WS_THICKFRAME | WS_MAXIMIZEBOX);
    }
    let mut extended = if options.parent.is_none() {
        WS_EX_APPWINDOW
    } else {
        0
    };
    if is_layered(options) {
        extended |= WS_EX_LAYERED;
    }
    (style, extended)
}

impl Window {
    pub(super) fn open(
        id: WindowId,
        options: WindowOptions,
        parent: Option<&Self>,
        dark: bool,
    ) -> Result<Rc<Self>, Error> {
        let (style, extended) = style(&options);
        let class = wide(CLASS);
        let title = wide(&options.title);
        // SAFETY: strings that end with zero, an instance and a parent that exist. Until its data is set, the procedure does nothing special.
        let handle = unsafe {
            CreateWindowExW(
                extended,
                class.as_ptr(),
                title.as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                0,
                0,
                parent.map_or(null_mut(), |p| p.handle),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if handle.is_null() {
            return Err(last_error("the window can't be created"));
        }
        let this = Rc::new(Self {
            id,
            handle,
            limits: Cell::new((options.min_size, options.max_size)),
            presentation: Cell::new(options.presentation),
            options,
            metrics: Cell::new(Metrics::default()),
            state: Cell::new(WindowState::default()),
            before_fullscreen: Cell::new(None),
            known: Cell::new(false),
            shown: Cell::new(false),
            wants_frame: Cell::new(true),
            urgent: Cell::new(true),
            clock: RefCell::new(Clock::new()),
            surface: RefCell::new(None),
            content: Cell::new(None),
            cursor: Cell::new(Cursor::Arrow),
            icons: Cell::new([null_mut(); 2]),
            buttons: Cell::new(Buttons::default()),
            inside: Cell::new(false),
            text_input: RefCell::new(None),
            composing: Cell::new(false),
            touched: Cell::new(false),
            drop_target: Cell::new(null_mut()),
            destroyed: Cell::new(false),
            #[cfg(feature = "accessibility")]
            adapter: RefCell::new(None),
            #[cfg(feature = "accessibility")]
            accessible: Rc::default(),
        });
        // SAFETY: the reference is given back when the window is destroyed.
        unsafe { SetWindowLongPtrW(handle, GWLP_USERDATA, Rc::into_raw(this.clone()) as isize) };
        this.set_dark(dark);
        Ok(this)
    }

    /// Everything that needs the window to be known already, because the system calls back.
    pub(super) fn prepare(self: &Rc<Self>) {
        let options = &self.options;
        text::disable(self.handle);
        if !options.decorations && !is_layered(options) {
            // One line of the frame inside keeps the shadow.
            let margins = MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 1,
            };
            // SAFETY: the window exists, and the margins are valid.
            unsafe { DwmExtendFrameIntoClientArea(self.handle, &raw const margins) };
            // Windows 11 draws a thin border around every window with a frame, which would cover the outermost pixels.
            self.set_attribute(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
        }
        if options.transparent && !is_layered(options) {
            // Blur behind an empty area: the only effect is that transparency is respected.
            // SAFETY: the region is ours, and copied.
            unsafe {
                let region = CreateRectRgn(0, 0, -1, -1);
                let blur = DWM_BLURBEHIND {
                    dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION,
                    fEnable: 1,
                    hRgnBlur: region,
                    fTransitionOnMaximized: 0,
                };
                DwmEnableBlurBehindWindow(self.handle, &raw const blur);
                DeleteObject(region);
            }
        }
        if let Some(icon) = options.icon.as_ref().filter(|i| i.is_valid()) {
            let small = create_icon(icon);
            let large = create_icon(icon);
            // SAFETY: the icons live as long as the window.
            unsafe {
                SendMessageW(self.handle, WM_SETICON, ICON_SMALL as usize, small as isize);
                SendMessageW(self.handle, WM_SETICON, ICON_BIG as usize, large as isize);
            }
            self.icons.set([small, large]);
        }
        self.update_metrics();
        self.place();
        if options.fullscreen {
            self.set_fullscreen(true);
        }
        #[cfg(feature = "accessibility")]
        self.create_adapter();
        self.known.set(true);
    }

    /// The first size and position.
    fn place(&self) {
        let scale = self.scale();
        let (mut width, mut height) = self.outer(self.options.size, self.dpi());
        // SAFETY: the window exists, and the structures are valid for writing.
        unsafe {
            let mut now: RECT = std::mem::zeroed();
            GetWindowRect(self.handle, &raw mut now);
            let (mut x, mut y) = (now.left, now.top);
            if let Some(position) = self.options.position {
                let frame = self.frame(self.dpi());
                x = (position.x * scale) as i32 + frame.left;
                y = (position.y * scale) as i32 + frame.top;
            } else {
                // The system has chosen without knowing the size.
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..std::mem::zeroed()
                };
                GetMonitorInfoW(
                    MonitorFromWindow(self.handle, MONITOR_DEFAULTTONEAREST),
                    &raw mut info,
                );
                let room = info.rcWork;
                let frame = self.outer(Size::default(), self.dpi());
                // A monitor that the system says nothing about has a side of 0, and then the size is as asked for.
                let px = |all: i32, frame: i32| match all {
                    0 => 0.0,
                    _ => ((all - frame).max(1) as f32 / scale).floor(),
                };
                let size = self.options.first_size(Size::new(
                    px(room.right - room.left, frame.0),
                    px(room.bottom - room.top, frame.1),
                ));
                (width, height) = self.outer(size, self.dpi());
                x = x.min(info.rcWork.right - width).max(info.rcWork.left);
                y = y.min(info.rcWork.bottom - height).max(info.rcWork.top);
            }
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
            SetWindowPos(self.handle, null_mut(), x, y, width, height, flags);
        }
    }

    fn scale(&self) -> f32 {
        self.dpi() as f32 / 96.0
    }

    /// Whether the window has no frame although the system thinks so.
    pub(super) fn hides_frame(&self) -> bool {
        !self.options.decorations && !is_layered(&self.options)
    }

    /// What the frame adds on each side: negative on the left and at the top. 96 dots per inch are a scale of 1.
    fn frame(&self, dpi: u32) -> RECT {
        // SAFETY: the window exists, and the rectangle is valid.
        unsafe {
            let mut r: RECT = std::mem::zeroed();
            if self.options.decorations && !self.state.get().fullscreen {
                let style = GetWindowLongPtrW(self.handle, GWL_STYLE) as u32;
                let extended = GetWindowLongPtrW(self.handle, GWL_EXSTYLE) as u32;
                AdjustWindowRectExForDpi(&raw mut r, style, 0, extended, dpi);
            }
            r
        }
    }

    fn dpi(&self) -> u32 {
        // SAFETY: the window exists.
        unsafe { GetDpiForWindow(self.handle) }.max(48)
    }

    /// The size with the frame for a size of the content, in pixels.
    fn outer(&self, size: Size, dpi: u32) -> (i32, i32) {
        let f = self.frame(dpi);
        let px = |v: f32| (v * dpi as f32 / 96.0).round() as i32;
        (
            px(size.width) + f.right - f.left,
            px(size.height) + f.bottom - f.top,
        )
    }

    /// The size with the frame that leaves the content as large as it is for the user, on a display with another scale. The system alone would
    /// scale the frame as well, whose parts don't grow evenly.
    pub(super) fn size_at(&self, dpi: u32) -> Option<(i32, i32)> {
        let state = self.state.get();
        let normal = !state.maximized && !state.fullscreen && !state.hidden;
        normal.then(|| self.outer(self.metrics.get().size, dpi))
    }

    pub(super) fn set_size(&self, size: Size) {
        let state = self.state.get();
        if state.maximized || state.fullscreen {
            return;
        }
        let (width, height) = self.outer(size, self.dpi());
        // SAFETY: the window exists.
        unsafe {
            SetWindowPos(
                self.handle,
                null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
            );
        }
    }

    pub(super) fn set_maximized(&self, on: bool) {
        if self.shown.get() {
            // SAFETY: the window exists.
            unsafe { ShowWindow(self.handle, if on { SW_MAXIMIZE } else { SW_RESTORE }) };
        }
    }

    pub(super) fn set_fullscreen(&self, on: bool) {
        if self.state.get().fullscreen == on {
            return;
        }
        // The style first: its messages ask for the frame.
        self.state.set(WindowState {
            fullscreen: on,
            ..self.state.get()
        });
        // SAFETY: the window exists, and the structures say their sizes.
        unsafe {
            if on {
                let mut placement = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    ..std::mem::zeroed()
                };
                GetWindowPlacement(self.handle, &raw mut placement);
                let style = GetWindowLongPtrW(self.handle, GWL_STYLE) as u32;
                self.before_fullscreen.set(Some((style, placement)));
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..std::mem::zeroed()
                };
                GetMonitorInfoW(
                    MonitorFromWindow(self.handle, MONITOR_DEFAULTTONEAREST),
                    &raw mut info,
                );
                let r = info.rcMonitor;
                SetWindowLongPtrW(
                    self.handle,
                    GWL_STYLE,
                    (style & !WS_OVERLAPPEDWINDOW) as isize,
                );
                let flags = SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
                SetWindowPos(
                    self.handle,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    flags,
                );
            } else if let Some((style, placement)) = self.before_fullscreen.take() {
                // The part that says whether it is visible may have changed.
                let now = GetWindowLongPtrW(self.handle, GWL_STYLE) as u32;
                let style = style & !WS_VISIBLE | now & WS_VISIBLE;
                SetWindowLongPtrW(self.handle, GWL_STYLE, style as isize);
                if self.shown.get() {
                    SetWindowPlacement(self.handle, &raw const placement);
                } else {
                    self.place();
                }
                let flags =
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
                SetWindowPos(self.handle, null_mut(), 0, 0, 0, 0, flags);
            }
        }
        self.queue(Event::State(self.state.get()));
    }

    pub(super) fn set_dark(&self, dark: bool) {
        self.set_attribute(DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark));
    }

    /// For attributes that are numbers of 4 bytes. Older systems don't know all of them, and do nothing then.
    fn set_attribute(&self, attribute: i32, value: u32) {
        // SAFETY: the window exists, and the value has this size.
        unsafe {
            DwmSetWindowAttribute(self.handle, attribute as u32, (&raw const value).cast(), 4);
        }
    }

    pub(super) fn set_cursor(&self, cursor: Cursor) {
        self.cursor.set(cursor);
        if self.inside.get() {
            self.show_cursor();
        }
    }

    pub(super) fn show_cursor(&self) {
        let name = match self.cursor.get() {
            Cursor::Hidden => {
                // SAFETY: none hides it.
                unsafe { SetCursor(null_mut()) };
                return;
            }
            Cursor::Arrow => IDC_ARROW,
            Cursor::Pointer | Cursor::Grab => IDC_HAND,
            Cursor::Text => IDC_IBEAM,
            Cursor::Crosshair => IDC_CROSS,
            Cursor::Move | Cursor::Grabbing => IDC_SIZEALL,
            Cursor::ResizeHorizontal => IDC_SIZEWE,
            Cursor::ResizeVertical => IDC_SIZENS,
            Cursor::ResizeFalling => IDC_SIZENWSE,
            Cursor::ResizeRising => IDC_SIZENESW,
            Cursor::NotAllowed => IDC_NO,
            Cursor::Wait => IDC_WAIT,
        };
        // SAFETY: one of the system's cursors, which are shared and never freed.
        unsafe { SetCursor(LoadCursorW(null_mut(), name)) };
    }

    /// Lets the user move or resize the window, as if a title bar or an edge was pressed. Not right now, because the system doesn't come back
    /// before the button is released.
    pub(super) fn drag(&self, command: u32) {
        // SAFETY: the window exists.
        unsafe {
            ReleaseCapture();
            PostMessageW(self.handle, WM_SYSCOMMAND, command as usize, 0);
        }
    }

    pub(super) fn raw(&self) -> Option<RawWindow> {
        let mut window = Win32WindowHandle::new(std::num::NonZeroIsize::new(self.handle as isize)?);
        // SAFETY: the program is loaded as long as it runs.
        window.hinstance =
            std::num::NonZeroIsize::new(unsafe { GetModuleHandleW(null()) } as isize);
        Some(RawWindow {
            window: window.into(),
            display: WindowsDisplayHandle::new().into(),
        })
    }

    /// Tells the program something, now or when it is done with what it does.
    pub(super) fn event(&self, event: Event) {
        self.queue(event);
        reactor::drain();
    }

    /// The same, but later.
    fn queue(&self, event: Event) {
        if self.known.get() {
            reactor::queue(Item::Event(self.id, event));
        }
    }

    /// Closes the window.
    pub(super) fn destroy(&self) {
        if !self.destroyed.replace(true) {
            drop::revoke(self.handle, self.drop_target.replace(null_mut()));
            // SAFETY: the window exists, and belongs to this thread.
            unsafe { DestroyWindow(self.handle) };
        }
    }

    /// Reads size and scale. True if they changed.
    pub(super) fn update_metrics(&self) -> bool {
        // SAFETY: the window exists, and the rectangle is valid for writing.
        let (width, height) = unsafe {
            if IsIconic(self.handle) != 0 {
                return false;
            }
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(self.handle, &raw mut r);
            (r.right as u32, r.bottom as u32)
        };
        let new = Metrics::from_pixels(width, height, self.scale());
        if new == self.metrics.get() {
            return false;
        }
        self.metrics.set(new);
        self.wants_frame.set(true);
        self.urgent.set(true);
        self.queue(Event::Resized(new));
        true
    }

    /// When it wants to draw, if it does and can.
    pub(super) fn frame_time(&self) -> Option<f64> {
        let hidden = self.state.get().hidden;
        (self.wants_frame.get() && !hidden).then(|| {
            if self.urgent.get() {
                f64::NEG_INFINITY
            } else {
                self.clock.borrow().due()
            }
        })
    }

    pub(super) fn set_presentation(&self, presentation: Presentation) {
        self.presentation.set(presentation);
        self.content.set(None);
        self.wants_frame.set(true);
        self.urgent.set(true);
    }

    /// Draws and shows a frame now. Does nothing while the program is running already; the frame is still wanted then.
    pub(super) fn draw(&self) {
        // First what the program may not know yet, such as the size.
        reactor::drain();
        let Metrics {
            width,
            height,
            scale,
            ..
        } = self.metrics.get();
        if self.destroyed.get() {
            return;
        }
        let external = self.presentation.get() == Presentation::External;
        let empty = width == 0 || height == 0;
        let result = reactor::with(|app, shell| {
            self.wants_frame.set(false);
            self.urgent.set(false);
            self.clock.borrow_mut().find_monitor(self.handle, false);
            let time = self.clock.borrow_mut().frame();
            if empty {
                return None;
            }
            let surface = if external {
                None
            } else {
                Some(self.surface(width, height)?)
            };
            let stride = surface.as_ref().map_or(0, |s| s.width);
            let pixels = match &surface {
                // SAFETY: it is that large, and stays alive because we have a reference. Only the program uses it now: GDI is done, and frames
                // aren't nested.
                Some(s) => unsafe {
                    std::slice::from_raw_parts_mut(s.pixels(), stride as usize * height as usize)
                },
                None => &mut [],
            };
            let known = !external && self.content.get() == Some((width, height));
            let target = Target {
                pixels,
                width,
                height,
                stride,
                format: PixelFormat::Bgra,
                scale,
                age: known.into(),
                stale: if known { Damage::NONE } else { Damage::ALL },
                time,
                previous: None,
            };
            let mut damage = app.frame(shell, self.id, target);
            if !known {
                damage = Damage::ALL;
            }
            surface.map(|s| (s, damage))
        });
        if result.is_none() || self.destroyed.get() {
            return;
        }
        if let Some(Some((surface, damage))) = result {
            self.content.set(Some((width, height)));
            let damage = damage.clipped(width, height);
            if is_layered(&self.options) {
                surface.blend_to(self.handle, width, height, &damage);
            } else if self.shown.get() {
                self.copy(&surface, damage.rects());
            }
        }
        if !self.shown.replace(true) {
            self.appear();
        }
    }

    /// Memory to draw into: the last picture, or new.
    fn surface(&self, width: u32, height: u32) -> Option<Rc<Surface>> {
        let mut surface = self.surface.borrow_mut();
        if !surface.as_ref().is_some_and(|s| s.fits(width, height)) {
            self.content.set(None);
            *surface = Surface::new(width, height).map(Rc::new);
        }
        surface.clone()
    }

    fn copy(&self, surface: &Surface, rects: &[PxRect]) {
        // SAFETY: the window exists, and the context is given back.
        unsafe {
            let dc = GetDC(self.handle);
            rects.iter().for_each(|&r| surface.copy_to(dc, r));
            ReleaseDC(self.handle, dc);
        }
    }

    /// Shows the window for the first time.
    fn appear(&self) {
        let maximized = self.options.maximized && !self.state.get().fullscreen;
        // SAFETY: the window exists.
        unsafe {
            ShowWindow(
                self.handle,
                if maximized {
                    SW_SHOWMAXIMIZED
                } else {
                    SW_SHOWNORMAL
                },
            )
        };
        // Before the system gets around to asking for it.
        self.paint(None);
        self.drop_target.set(drop::register(self));
    }

    /// The system needs the content, or a part of it.
    fn paint(&self, part: Option<(windows_sys::Win32::Graphics::Gdi::HDC, PxRect)>) {
        if is_layered(&self.options) {
            return;
        }
        let Metrics { width, height, .. } = self.metrics.get();
        if self.content.get() != Some((width, height)) {
            self.wants_frame.set(true);
            self.urgent.set(true);
            if self.shown.get() {
                self.draw();
            }
            return;
        }
        let Some(surface) = self.surface.borrow().clone() else {
            return;
        };
        match part {
            Some((dc, rect)) => surface.copy_to(dc, rect),
            None => self.copy(&surface, &[PxRect::new(0, 0, width as i32, height as i32)]),
        }
    }

    pub(super) fn on_paint(&self) {
        // SAFETY: only while the system asks for it, and ended before anything else is drawn.
        let rect = unsafe {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(self.handle, &raw mut paint);
            let r = paint.rcPaint;
            let rect = PxRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
            let Metrics { width, height, .. } = self.metrics.get();
            let known = self.content.get() == Some((width, height));
            if known {
                self.paint(Some((dc, rect)));
            }
            EndPaint(self.handle, &raw const paint);
            (!known).then_some(rect)
        };
        if rect.is_some() {
            self.paint(None);
        } else if self.presentation.get() == Presentation::External {
            self.wants_frame.set(true);
        }
    }

    /// The size changed, or the window was minimized, maximized or restored.
    pub(super) fn on_size(&self, kind: u32) {
        let old = self.state.get();
        let new = WindowState {
            maximized: match kind {
                SIZE_MAXIMIZED => !old.fullscreen,
                SIZE_RESTORED => false,
                _ => old.maximized,
            },
            fullscreen: old.fullscreen,
            hidden: kind == SIZE_MINIMIZED,
            covered: false,
        };
        self.state.set(new);
        let resized = self.update_metrics();
        if new != old {
            self.queue(Event::State(new));
        }
        reactor::drain();
        // Now and not with the next turn of the loop: the system shows the new size as soon as this returns.
        if resized && self.shown.get() && !new.hidden {
            self.draw();
        }
    }

    pub(super) fn on_limits(&self, info: &mut MINMAXINFO) {
        let (min, max) = self.limits.get();
        if let Some(min) = min {
            let (width, height) = self.outer(min, self.dpi());
            info.ptMinTrackSize = POINT {
                x: width,
                y: height,
            };
        }
        if let Some(max) = max {
            let (width, height) = self.outer(max, self.dpi());
            info.ptMaxTrackSize = POINT {
                x: width,
                y: height,
            };
        }
    }

    /// Where the content is on the desktop, in pixels.
    pub(super) fn origin(&self) -> POINT {
        let mut origin = POINT { x: 0, y: 0 };
        // SAFETY: the window exists, and the point is valid for writing.
        unsafe { ClientToScreen(self.handle, &raw mut origin) };
        origin
    }

    /// Logical coordinates in the window for a place in it, in pixels.
    pub(super) fn point(&self, x: f32, y: f32) -> Point {
        let scale = self.metrics.get().scale;
        Point::new(x / scale, y / scale)
    }

    #[cfg(feature = "accessibility")]
    fn create_adapter(&self) {
        let Some(state) = super::state() else { return };
        let handler = Actions {
            window: self.id,
            wake: state.wake.clone(),
        };
        // The system may send messages, so nothing may be borrowed yet.
        let adapter =
            accesskit_windows::Adapter::new(accesskit_windows::HWND(self.handle), false, handler);
        self.adapter.replace(Some(adapter));
    }

    /// Gives the system the tree that it still waits for.
    #[cfg(feature = "accessibility")]
    pub(super) fn complete_accessibility(&self) {
        if let Some(tree) = crate::assist::wanted(self.id, &self.accessible) {
            self.update_accessibility(tree);
        }
    }

    #[cfg(feature = "accessibility")]
    pub(super) fn update_accessibility(&self, update: accesskit::TreeUpdate) {
        let events = self
            .adapter
            .borrow_mut()
            .as_mut()
            .and_then(|a| a.update_if_active(|| update));
        // The system may ask for more meanwhile, so nothing may be borrowed.
        if let Some(events) = events {
            events.raise();
        }
    }

    #[cfg(feature = "accessibility")]
    pub(super) fn on_get_object(&self, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let (w, l) = (accesskit_windows::WPARAM(w), accesskit_windows::LPARAM(l));
        let mut adapter = self.adapter.try_borrow_mut().ok()?;
        let mut activation = Activation {
            window: self.id,
            status: self.accessible.clone(),
        };
        let result = adapter
            .as_mut()?
            .handle_wm_getobject(w, l, &mut activation)?;
        std::mem::drop(adapter);
        // What happened while the program built its tree.
        reactor::drain();
        let result: accesskit_windows::LRESULT = result.into();
        Some(result.0)
    }

    pub(super) fn on_focus(&self, on: bool) {
        #[cfg(feature = "accessibility")]
        {
            let events = self
                .adapter
                .borrow_mut()
                .as_mut()
                .and_then(|a| a.update_window_focus_state(on));
            if let Some(events) = events {
                events.raise();
            }
        }
        self.event(Event::Focus(on));
        if on {
            keyboard::update_modifiers(self);
        }
    }
}

/// Hands what assistive programs want to the main thread.
#[cfg(feature = "accessibility")]
struct Actions {
    window: WindowId,
    wake: std::sync::Arc<super::Wake>,
}

#[cfg(feature = "accessibility")]
impl accesskit::ActionHandler for Actions {
    fn do_action(&mut self, request: accesskit::ActionRequest) {
        self.wake
            .deliver(super::Delivery::Action(self.window, Box::new(request)));
    }
}

fn create_icon(icon: &Icon) -> HICON {
    let bgra: Vec<u8> = icon
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| [b, g, r, a])
        .collect();
    // One bit for each pixel in rows of whole 16 bit words. Not used, because the colors have transparency.
    let mask = vec![0u8; icon.width.div_ceil(16) as usize * 2 * icon.height as usize];
    // SAFETY: both have as many bytes as the size needs.
    unsafe {
        CreateIcon(
            null_mut(),
            icon.width as i32,
            icon.height as i32,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    }
}
