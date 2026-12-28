//! Time and random numbers.

use mosaic_abi::Day;

use crate::abi::Op;
use crate::ops::FrameWait;
use crate::runtime::with;

/// What a test sees: always the same.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fake {
    random: u32,
}

impl Fake {
    #[cfg(feature = "headless")]
    pub const NEW: Self = Self { random: 1 };
    /// The time since 1970 when the clock of the platform is at 0.
    const EPOCH: f64 = 1_700_000_000_000.0;
    /// How far the place is from UTC.
    const OFFSET: f64 = 3_600_000.0;

    fn random(&mut self) -> f64 {
        self.random = self
            .random
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        f64::from(self.random) / 4_294_967_296.0
    }
}

/// ms since some moment. It stands still while the program runs.
#[unsafe(no_mangle)]
pub extern "C" fn mos_time() -> f64 {
    with(|rt| rt.time)
}

/// ms since 1970, when the turn began.
#[unsafe(no_mangle)]
pub extern "C" fn mos_clock_now() -> f64 {
    with(|rt| {
        let now = match rt.fake {
            Some(_) => Fake::EPOCH + rt.time,
            None => *rt.epoch.get_or_insert_with(since_1970),
        };
        rt.epoch = Some(now);
        now
    })
}

/// How far the clocks here are from UTC at a time, in ms.
#[unsafe(no_mangle)]
pub extern "C" fn mos_clock_utc_offset(at: f64) -> f64 {
    with(|rt| rt.offsets([at])[0])
}

impl crate::runtime::Runtime {
    /// The same for several times, by the clocks that this place has now.
    pub(crate) fn offsets<const N: usize>(&self, at: [f64; N]) -> [f64; N] {
        if self.fake.is_some() {
            return [Fake::OFFSET; N];
        }
        // `localtime_r` may go on with what was right when it was first called.
        #[cfg(unix)]
        // SAFETY: nothing here changes the variables of the environment, which this reads.
        unsafe {
            tzset();
        }
        at.map(utc_offset)
    }

    /// The day that it is here. In a test it never ends.
    pub(crate) fn day(&self) -> Day {
        if self.fake.is_some() {
            return Day {
                number: 0,
                left: f64::INFINITY,
            };
        }
        Day::at(since_1970(), |at| self.offsets([at])[0])
    }
}

#[cfg(unix)]
unsafe extern "C" {
    /// Finds out which time zone the system has now. Only some systems have it in `libc`.
    fn tzset();
}

/// Goes on with the next frame.
#[unsafe(no_mangle)]
pub extern "C" fn mos_clock_frame(op: *mut Op) {
    with(|rt| {
        let ticket = rt.ops.add(op);
        rt.ops.frames.push(FrameWait {
            ticket,
            since: rt.time,
            last: rt.last_frame,
        });
    });
}

/// 0 up to 1, with 53 bits that nobody can predict.
#[unsafe(no_mangle)]
pub extern "C" fn mos_random_float() -> f64 {
    with(|rt| match &mut rt.fake {
        Some(fake) => fake.random(),
        None => (rt.random.next() >> 11) as f64 / (1u64 << 53) as f64,
    })
}

/// Numbers from a secret of the system.
#[derive(Default)]
pub(crate) struct Random {
    #[cfg(not(target_family = "wasm"))]
    secret: std::hash::RandomState,
    #[cfg(not(target_family = "wasm"))]
    count: u64,
}

impl Random {
    /// The standard library asks the system for the secret of each `RandomState`, and its hash function was made so that nobody can find out the
    /// secret from hashes.
    #[cfg(not(target_family = "wasm"))]
    pub fn next(&mut self) -> u64 {
        use std::hash::BuildHasher;
        self.count += 1;
        self.secret.hash_one(self.count)
    }

    #[cfg(target_family = "wasm")]
    pub fn next(&mut self) -> u64 {
        crate::front::web::random()
    }
}

pub(crate) fn since_1970() -> f64 {
    #[cfg(not(target_family = "wasm"))]
    {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        now.map_or(0.0, |time| (time.as_secs_f64() * 1000.0).floor())
    }
    #[cfg(target_family = "wasm")]
    crate::front::web::since_1970()
}

#[cfg(unix)]
fn utc_offset(at: f64) -> f64 {
    let seconds = (at / 1000.0).floor();
    // SAFETY: `localtime_r` only writes to `parts`.
    unsafe {
        let mut parts: libc::tm = std::mem::zeroed();
        let seconds = seconds as libc::time_t;
        if libc::localtime_r(&raw const seconds, &raw mut parts).is_null() {
            return 0.0;
        }
        parts.tm_gmtoff as f64 * 1000.0
    }
}

#[cfg(windows)]
fn utc_offset(at: f64) -> f64 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    };
    /// From 1601 to 1970, in steps of 100 ns.
    const FROM_1601: f64 = 116_444_736_000_000_000.0;
    let utc = (at.floor() * 10_000.0 + FROM_1601).max(0.0) as u64;
    // SAFETY: these only write to the variables here.
    unsafe {
        let from = FILETIME {
            dwLowDateTime: utc as u32,
            dwHighDateTime: (utc >> 32) as u32,
        };
        let mut parts: SYSTEMTIME = std::mem::zeroed();
        let mut local: SYSTEMTIME = std::mem::zeroed();
        let mut to: FILETIME = std::mem::zeroed();
        let done = FileTimeToSystemTime(&raw const from, &raw mut parts) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &raw const parts, &raw mut local)
                != 0
            && SystemTimeToFileTime(&raw const local, &raw mut to) != 0;
        if !done {
            return 0.0;
        }
        let local = u64::from(to.dwHighDateTime) << 32 | u64::from(to.dwLowDateTime);
        // Both without the part of a second that the system leaves out.
        ((local as f64 - utc as f64) / 10_000_000.0).round() * 1000.0
    }
}

#[cfg(target_family = "wasm")]
fn utc_offset(at: f64) -> f64 {
    crate::front::web::utc_offset(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_numbers_differ_and_fill_the_range() {
        let mut random = Random::default();
        let mut other = Random::default();
        assert_ne!(random.next(), other.next());
        let all: Vec<f64> = (0..10_000)
            .map(|_| (random.next() >> 11) as f64 / (1u64 << 53) as f64)
            .collect();
        assert!(all.iter().all(|x| (0.0..1.0).contains(x)));
        let mean = all.iter().sum::<f64>() / all.len() as f64;
        assert!((0.47..0.53).contains(&mean), "{mean}");
        for tenth in 0..10 {
            let count = all.iter().filter(|x| (**x * 10.0) as i32 == tenth).count();
            assert!((800..1200).contains(&count), "{tenth}: {count}");
        }
    }
}
