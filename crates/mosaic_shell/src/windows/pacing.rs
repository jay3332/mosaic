//! Frames in step with the display.

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{DWM_TIMING_INFO, DwmGetCompositionTimingInfo};
use windows_sys::Win32::Graphics::Gdi::{
    DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, HMONITOR,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
};

use super::{from_counter, now};

/// When one window may draw.
pub(super) struct Clock {
    monitor: HMONITOR,
    /// Milliseconds from one picture of the display to the next.
    period: f64,
    /// When the last frame was drawn, and for when.
    last: f64,
    last_seen: f64,
}

impl Clock {
    pub(super) fn new() -> Self {
        Self {
            monitor: std::ptr::null_mut(),
            period: 1000.0 / 60.0,
            last: f64::NEG_INFINITY,
            last_seen: f64::NEG_INFINITY,
        }
    }

    /// The window may be on another monitor, or the monitor may have changed.
    pub(super) fn find_monitor(&mut self, window: HWND, changed: bool) {
        // SAFETY: the window exists.
        let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
        if monitor != self.monitor || changed {
            self.monitor = monitor;
            self.period = period(monitor).unwrap_or(1000.0 / 60.0);
        }
    }

    /// When the next frame may be drawn: right after the picture of the display that shows the last one began.
    pub(super) fn due(&self) -> f64 {
        if now() - self.last >= self.period {
            return self.last;
        }
        next(self.phase(), self.period, self.last)
    }

    /// A moment at which the display began a picture.
    fn phase(&self) -> f64 {
        let mut info = DWM_TIMING_INFO {
            cbSize: size_of::<DWM_TIMING_INFO>() as u32,
            // SAFETY: only numbers.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: the structure says its size.
        let result = unsafe { DwmGetCompositionTimingInfo(std::ptr::null_mut(), &raw mut info) };
        // It speaks of the main monitor. With another rate our own rhythm is better.
        let period = from_counter(info.qpcRefreshPeriod as i64);
        let known =
            result >= 0 && info.qpcVBlank != 0 && (period - self.period).abs() < self.period * 0.05;
        if known {
            from_counter(info.qpcVBlank as i64)
        } else {
            self.last_seen
        }
    }

    /// A frame is drawn now. Returns when it will be seen.
    pub(super) fn frame(&mut self) -> f64 {
        let now = now();
        self.last = now;
        // The compositor takes it over with the next picture, and it is on the display after that.
        let mut seen = next(self.phase(), self.period, now);
        if !seen.is_finite() {
            seen = now + self.period;
        }
        // Animations never go back, nor stand still.
        self.last_seen = seen.max(self.last_seen + self.period * 0.5);
        self.last_seen
    }
}

/// The first beat after a time.
fn next(phase: f64, period: f64, time: f64) -> f64 {
    if !phase.is_finite() {
        return time + period;
    }
    phase + (((time - phase) / period).floor() + 1.0) * period
}

/// How long a monitor shows a picture.
fn period(monitor: HMONITOR) -> Option<f64> {
    // SAFETY: the structures are only numbers and say their sizes. The name of the device ends with zero.
    let frequency = unsafe {
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) == 0 {
            return None;
        }
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &raw mut mode) == 0 {
            return None;
        }
        mode.dmDisplayFrequency
    };
    // Whole numbers stand for 59.94 and the like. 0 and 1 mean the default.
    (20..=1000)
        .contains(&frequency)
        .then(|| 1000.0 / f64::from(frequency))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beats() {
        assert_eq!(next(100.0, 10.0, 135.0), 140.0);
        assert_eq!(next(100.0, 10.0, 140.0), 150.0);
        // The last known one may be in the future.
        assert_eq!(next(100.0, 10.0, 65.0), 70.0);
        assert_eq!(next(f64::NEG_INFINITY, 10.0, 65.0), 75.0);
    }

    #[test]
    fn frames_go_forward() {
        let mut clock = Clock::new();
        let first = clock.frame();
        let second = clock.frame();
        assert!(first.is_finite() && second > first + 5.0);
        assert!(clock.due() >= clock.last);
    }
}
