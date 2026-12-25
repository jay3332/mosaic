//! What the system tells a window.

use std::ptr::null_mut;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::window::Window;
use super::{State, drop, input, keyboard, state, text};
use crate::event::{Event, Notice};
use crate::reactor::{self, Item};

/// The timer that runs while the system has a loop of its own.
const TIMER: usize = 1;

/// Runs a turn of the loop from time to time while the system runs its own.
struct Meanwhile(HWND);

impl Meanwhile {
    fn new(window: HWND) -> Self {
        // SAFETY: the window exists. The shortest time there is.
        unsafe { SetTimer(window, TIMER, USER_TIMER_MINIMUM, None) };
        Self(window)
    }
}

impl Drop for Meanwhile {
    fn drop(&mut self) {
        // SAFETY: does nothing if the window is gone.
        unsafe { KillTimer(self.0, TIMER) };
    }
}

/// # Safety
/// Only for the system to call.
pub(super) unsafe extern "system" fn procedure(
    handle: HWND,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    // SAFETY: the arguments are the system's own, for one of our windows.
    let default = || unsafe { DefWindowProcW(handle, message, w, l) };
    // SAFETY: zero until the window is ready, and then a reference that was made with `Rc::into_raw`.
    let data = unsafe { GetWindowLongPtrW(handle, GWLP_USERDATA) } as *const Window;
    if data.is_null() {
        return default();
    }
    // SAFETY: as above. Counted, because the window may be destroyed while this runs.
    let this = unsafe {
        Rc::increment_strong_count(data);
        Rc::from_raw(data)
    };
    let Some(state) = state() else {
        return default();
    };
    // A panic must not go through the system's code. It ends the program there, which is what happens without this, too.
    handle_message(&state, &this, message, w, l).unwrap_or_else(default)
}

/// None leaves the message to the system.
fn handle_message(
    state: &Rc<State>,
    this: &Rc<Window>,
    message: u32,
    w: WPARAM,
    l: LPARAM,
) -> Option<LRESULT> {
    let default = || {
        // SAFETY: the arguments are the system's own.
        Some(unsafe { DefWindowProcW(this.handle, message, w, l) })
    };
    if let Some(result) = input::handle(this, message, w, l)
        .or_else(|| keyboard::handle(state, this, message, w, l))
        .or_else(|| text::handle(this, message, w, l))
    {
        return result;
    }
    match message {
        WM_PAINT => this.on_paint(),
        // There is always a picture for all of it.
        WM_ERASEBKGND => return Some(1),
        WM_SIZE => this.on_size(w as u32),
        WM_MOVE => {
            let origin = this.origin();
            this.clock.borrow_mut().find_monitor(this.handle, false);
            if !this.state.get().hidden {
                this.event(Event::Moved(this.point(origin.x as f32, origin.y as f32)));
            }
        }
        WM_GETMINMAXINFO => {
            // SAFETY: what the message carries.
            this.on_limits(unsafe { &mut *(l as *mut MINMAXINFO) });
        }
        WM_WINDOWPOSCHANGING => {
            // Otherwise the system keeps the old picture at the upper left until the new one is there.
            // SAFETY: what the message carries.
            let position = unsafe { &mut *(l as *mut WINDOWPOS) };
            if position.flags & SWP_NOSIZE == 0 {
                position.flags |= SWP_NOCOPYBITS;
            }
            return default();
        }
        WM_NCCALCSIZE if w != 0 && this.hides_frame() => {
            // The content takes all of it. Maximized windows are larger than the screen by the frame that isn't there.
            // SAFETY: what the message carries. The window exists.
            unsafe {
                if IsZoomed(this.handle) != 0 && !this.state.get().fullscreen {
                    let r = &mut (*(l as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                    let dpi = GetDpiForWindow(this.handle);
                    let border = GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let x = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + border;
                    let y = GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + border;
                    r.left += x;
                    r.right -= x;
                    r.top += y;
                    r.bottom -= y;
                }
            }
        }
        WM_NCACTIVATE if this.hides_frame() => {
            // SAFETY: -1 keeps the system from drawing the frame that isn't there.
            return Some(unsafe { DefWindowProcW(this.handle, message, w, -1) });
        }
        WM_GETDPISCALEDSIZE => {
            let Some((cx, cy)) = this.size_at(w as u32) else {
                return default();
            };
            // SAFETY: the message wants the size there.
            unsafe { *(l as *mut SIZE) = SIZE { cx, cy } };
            return Some(1);
        }
        WM_DPICHANGED => {
            // SAFETY: the message carries the rectangle that fits the new scale.
            unsafe {
                let r = *(l as *const RECT);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(
                    this.handle,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    flags,
                );
            }
            if this.update_metrics() && this.shown.get() {
                this.draw();
            }
        }
        WM_DISPLAYCHANGE => {
            this.clock.borrow_mut().find_monitor(this.handle, true);
            return default();
        }
        WM_SETCURSOR if l as u32 & 0xffff == HTCLIENT => {
            this.show_cursor();
            return Some(1);
        }
        WM_SETFOCUS => this.on_focus(true),
        WM_KILLFOCUS => this.on_focus(false),
        WM_CLOSE => this.event(Event::CloseRequested),
        WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
            let _meanwhile = Meanwhile::new(this.handle);
            return default();
        }
        WM_SYSCOMMAND => {
            // Alt alone would wait for a key that opens a menu, and there is none.
            if w as u32 & 0xfff0 == SC_KEYMENU && l != ' ' as isize {
                return Some(0);
            }
            let _meanwhile = Meanwhile::new(this.handle);
            return default();
        }
        WM_TIMER if w == TIMER => {
            state.wake.collect();
            state.turn();
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            state.update_appearance();
            return default();
        }
        WM_ENDSESSION if w != 0 => reactor::post(Item::Notice(Notice::Suspended)),
        #[cfg(feature = "accessibility")]
        WM_GETOBJECT => return this.on_get_object(w, l),
        WM_NCDESTROY => {
            // Destroyed by the system, with its owner.
            if !this.destroyed.replace(true) {
                drop::revoke(this.handle, this.drop_target.replace(null_mut()));
                state.windows.borrow_mut().retain(|w| !Rc::ptr_eq(w, this));
            }
            // SAFETY: the icons and the reference that was given to the window. No message comes after this one.
            unsafe {
                this.icons
                    .get()
                    .iter()
                    .filter(|i| !i.is_null())
                    .for_each(|&i| {
                        DestroyIcon(i);
                    });
                let data = SetWindowLongPtrW(this.handle, GWLP_USERDATA, 0) as *const Window;
                Rc::decrement_strong_count(data);
            }
            return default();
        }
        _ => return None,
    }
    Some(0)
}
