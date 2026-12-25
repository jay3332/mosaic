//! Frames in step with the display, through the Present extension.
//!
//! The server is asked to tell when the display has shown another picture, and only when a frame is wanted. Without the extension a timer
//! does it.

use std::ffi::c_void;
use std::rc::Rc;

use super::connection::Connection;
use super::ffi::*;

/// What is needed to ask the server.
pub(super) struct Present {
    xcb: Xcb,
    present: XcbPresent,
    connection: *mut c_void,
}

impl Present {
    pub(super) fn load(c: &Connection) -> Option<Rc<Self>> {
        let bridge = XlibXcb::load()?;
        let (xcb, present) = (Xcb::load()?, XcbPresent::load()?);
        // SAFETY: the display is open. The description of the extension is a static of the library. The answer, whose second word starts with
        // the number and presence of the extension, belongs to the library.
        unsafe {
            let connection = (bridge.XGetXCBConnection)(c.display);
            let info = (xcb.xcb_get_extension_data)(connection, present.xcb_present_id);
            // xcb_query_extension_reply_t: type, padding, sequence (2), length (4), present, …
            if info.is_null() || (*info)[8] == 0 {
                return None;
            }
            Some(Rc::new(Self {
                xcb,
                present,
                connection,
            }))
        }
    }
}

/// `xcb_present_complete_notify_event_t`, which is packed.
#[repr(C, packed)]
struct Complete {
    head: [u8; 8],
    event_type: u16,
    kind: u8,
    mode: u8,
    event: u32,
    window: u32,
    serial: u32,
    ust: u64,
    full_sequence: u32,
    msc: u64,
}

/// After this many milliseconds without an answer a frame is drawn anyway.
const TIMEOUT: f64 = 1000.0;

/// Whether the display is ready for another frame.
#[derive(Clone, Copy, PartialEq)]
enum State {
    /// Nobody asked. The time of the last frame decides.
    Unknown,
    /// Asked at this time.
    Asked(f64),
    /// The answer was yes.
    Ready,
}

/// When one window may draw.
pub(super) struct Clock {
    present: Option<Rc<Present>>,
    window: u32,
    queue: *mut c_void,
    serial: u32,
    state: State,
    rhythm: Rhythm,
    last_frame: f64,
    /// What was said about the last frame, when it will be seen.
    last_seen: f64,
}

impl Clock {
    pub(super) fn new(present: Option<Rc<Present>>, window: Window) -> Self {
        let window = window as u32;
        let mut queue = std::ptr::null_mut();
        if let Some(p) = &present {
            const COMPLETE_NOTIFY_MASK: u32 = 2;
            // SAFETY: the connection is open and the window exists. Special events are taken out of the queue that Xlib reads.
            unsafe {
                let id = (p.xcb.xcb_generate_id)(p.connection);
                (p.present.xcb_present_select_input)(
                    p.connection,
                    id,
                    window,
                    COMPLETE_NOTIFY_MASK,
                );
                queue = (p.xcb.xcb_register_for_special_xge)(
                    p.connection,
                    p.present.xcb_present_id,
                    id,
                    std::ptr::null_mut(),
                );
            }
        }
        let mut clock = Self {
            present: present.filter(|_| !queue.is_null()),
            window,
            queue,
            serial: 0,
            state: State::Unknown,
            rhythm: Rhythm::default(),
            last_frame: f64::NEG_INFINITY,
            last_seen: f64::NEG_INFINITY,
        };
        // Where the display is now. The answer is there before the first animation needs it.
        clock.ask(0);
        clock
    }

    fn ask(&mut self, count: u64) {
        if let Some(p) = &self.present {
            self.serial = self.serial.wrapping_add(1);
            // SAFETY: as in `new`.
            unsafe {
                (p.present.xcb_present_notify_msc)(
                    p.connection,
                    self.window,
                    self.serial,
                    count,
                    0,
                    0,
                );
            }
        }
    }

    /// Reads answers. Xlib has already taken them from the connection.
    pub(super) fn pump(&mut self) {
        let Some(p) = &self.present else { return };
        loop {
            // SAFETY: the queue is registered. An event is allocated with `malloc` for us, and as large as the server says; the one selected is this
            // one.
            let event = unsafe {
                let event = (p.xcb.xcb_poll_for_special_event)(p.connection, self.queue);
                if event.is_null() {
                    return;
                }
                let copy = event.cast::<Complete>().read_unaligned();
                libc::free(event);
                copy
            };
            let (count, shown, serial) = (event.msc, event.ust as f64 / 1000.0, event.serial);
            self.rhythm.follow(count, shown);
            if serial == self.serial && matches!(self.state, State::Asked(_)) {
                self.state = State::Ready;
            }
        }
    }

    /// Whether a frame can be drawn now. If not, the answer changes after an event or at the time that `deadline` says.
    pub(super) fn ready(&mut self, now: f64) -> bool {
        match self.state {
            State::Ready => true,
            State::Asked(since) => now >= since + TIMEOUT,
            State::Unknown if now >= self.last_frame + self.rhythm.interval => true,
            State::Unknown => {
                if self.present.is_some() {
                    self.state = State::Asked(now);
                    self.ask(self.rhythm.count + self.rhythm.passed(now) + 1);
                }
                false
            }
        }
    }

    /// When to look again although no event arrived.
    pub(super) fn deadline(&self) -> f64 {
        match self.state {
            State::Asked(since) => since + TIMEOUT,
            _ => self.last_frame + self.rhythm.interval,
        }
    }

    pub(super) fn frame_drawn(&mut self, now: f64) {
        self.last_frame = match self.present {
            Some(_) => now,
            // Nobody says when the display shows a picture, so it counts as one that does at each multiple of the interval, as in
            // `next_picture`. If the next frame were due an interval after now, the time to draw this one would come on top each time.
            None => {
                let r = &self.rhythm;
                r.shown + r.passed(now) as f64 * r.interval
            }
        };
        // An answer that is still on its way belongs to the past.
        self.state = State::Unknown;
    }

    /// When a frame drawn now will be seen.
    pub(super) fn next_picture(&mut self, now: f64) -> f64 {
        let r = &self.rhythm;
        let next = r.shown + (r.passed(now) + 1) as f64 * r.interval;
        // Animations never go back, nor stand still.
        self.last_seen = next.max(self.last_seen + r.interval * 0.5);
        self.last_seen
    }
}

/// How the display goes on, from what it has said.
struct Rhythm {
    /// Pictures it has shown, and when it showed the last known one, in milliseconds.
    count: u64,
    shown: f64,
    /// Milliseconds per picture.
    interval: f64,
    /// Another interval that the last answer suggested.
    other: f64,
}

impl Default for Rhythm {
    fn default() -> Self {
        Self {
            count: 0,
            shown: 0.0,
            interval: 1000.0 / 60.0,
            other: 0.0,
        }
    }
}

impl Rhythm {
    /// A picture was shown. The times of servers without a real display tremble by milliseconds, so they are followed slowly: what an
    /// animation shows must not tremble, too.
    fn follow(&mut self, count: u64, shown: f64) {
        let pictures = count.wrapping_sub(self.count) as i64 as f64;
        let expected = self.shown + pictures * self.interval;
        let error = shown - expected;
        if self.count > 0 && pictures > 0.0 && pictures < 100.0 && error.abs() < self.interval * 0.8
        {
            // Never far from what displays do.
            self.interval = (self.interval + error / pictures * 0.05).clamp(2.0, 100.0);
            self.shown = expected + error * 0.1;
        } else {
            let interval = (shown - self.shown) / pictures;
            // Another display after the window was moved gives nonsense, and a single answer may only be late.
            if self.count > 0 && pictures > 0.0 && (2.0..=100.0).contains(&interval) {
                if (interval - self.other).abs() < interval * 0.1 {
                    self.interval = interval;
                }
                self.other = interval;
            }
            self.shown = shown;
        }
        self.count = count;
    }

    /// How many more pictures it has shown since.
    fn passed(&self, now: f64) -> u64 {
        ((now - self.shown) / self.interval).max(0.0) as u64
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(p) = &self.present {
            // SAFETY: the queue was registered and is not used again.
            unsafe { (p.xcb.xcb_unregister_for_special_event)(p.connection, self.queue) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_rate_is_found() {
        let mut r = Rhythm::default();
        r.follow(1000, 50_000.0);
        for i in 1..400 {
            r.follow(1000 + i, 50_000.0 + i as f64 * 1000.0 / 144.0);
        }
        assert!((r.interval - 1000.0 / 144.0).abs() < 0.05, "{}", r.interval);
        assert_eq!(r.passed(r.shown + 20.0), 2);
        // After the window has moved to another display.
        r.follow(17, 90_000.0);
        assert_eq!((r.count, r.shown), (17, 90_000.0));
    }

    #[test]
    fn rates_far_from_the_usual_are_found_soon() {
        for rate in [24.0, 30.0, 360.0] {
            let mut r = Rhythm::default();
            for i in 0..4 {
                r.follow(1000 + i, 50_000.0 + i as f64 * 1000.0 / rate);
            }
            assert!(
                (r.interval - 1000.0 / rate).abs() < 0.05,
                "{rate}: {}",
                r.interval
            );
        }
    }

    /// Servers without a real display say when they answered, which is any time while the picture is shown.
    #[test]
    fn one_late_answer_is_no_other_rate() {
        let interval = 1000.0 / 60.0;
        for late in [2.0, 8.0, 14.0, 16.0] {
            for which in 0..4 {
                let mut r = Rhythm::default();
                for i in 0..12 {
                    let time = 50_000.0 + i as f64 * interval + if i == which { late } else { 0.0 };
                    r.follow(1000 + i, time);
                    assert!(
                        (r.interval - interval).abs() < 1.5,
                        "{late} at {which}: {} after {i}",
                        r.interval
                    );
                }
            }
        }
    }

    /// Without the extension.
    #[test]
    fn a_timer_draws_as_many_frames_as_there_are_pictures() {
        let interval = Rhythm::default().interval;
        for (drawing, pictures) in [(0.5, 1), (10.0, 1), (20.0, 2)] {
            let mut clock = Clock::new(None, 1);
            let (mut now, mut seen) = (50_000.0, Vec::new());
            while seen.len() < 60 {
                if clock.ready(now) {
                    seen.push(clock.next_picture(now));
                    now += drawing;
                    clock.frame_drawn(now);
                }
                // As `wait` does it, in whole milliseconds.
                now += (clock.deadline() - now).ceil().max(0.0);
            }
            // The first frame comes at any time between two pictures.
            for pair in seen[1..].windows(2) {
                let step = pair[1] - pair[0];
                assert!(
                    (step - interval * pictures as f64).abs() < 0.001,
                    "{drawing}: {step}"
                );
            }
        }
    }

    #[test]
    fn trembling_times_are_smoothed() {
        let mut r = Rhythm::default();
        let time = |i: u64| i as f64 * 16.667 + if i.is_multiple_of(2) { 4.0 } else { -4.0 };
        r.follow(1, time(1));
        let mut last = 0.0;
        for i in 2..200 {
            r.follow(i, time(i));
            if i > 50 {
                let step = r.shown - last;
                assert!((step - 16.667).abs() < 1.5, "{step}");
            }
            last = r.shown;
        }
    }
}
