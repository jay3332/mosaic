//! Which frame of a device belongs to a moment.

use std::time::Instant;

/// A change that is smaller than this many seconds doesn't count. So the distance between two sounds is exact, and only now
/// and then follows the clock of the computer, which isn't quite as fast as that of the device.
const NEAR: f64 = 0.002;

/// The clock of an open device. It goes by the frames that the device takes, because a rhythm is heard by them.
///
/// Devices ask early and late and for several pieces at once, but never earlier than they can. So the most that they were
/// ahead of the time in the last one or two seconds says where they are.
#[derive(Default)]
pub(super) struct Clock {
    /// When the device asked first. All times are seconds from here.
    zero: Option<Instant>,
    /// How many seconds of sound went to the device.
    sent: f64,
    /// How many seconds the device is ahead of the time.
    ahead: f64,
    /// The most that it was ahead in the second before this one, and in this one.
    most: [f64; 2],
    /// When this second is over.
    until: f64,
}

/// The seconds from one moment to another, which may be before it.
fn seconds(from: Instant, to: Instant) -> f64 {
    let after = to.saturating_duration_since(from).as_secs_f64();
    after - from.saturating_duration_since(to).as_secs_f64()
}

impl Clock {
    /// The device asks for more at this moment.
    pub fn tick(&mut self, now: Instant) {
        let is_first = self.zero.is_none();
        let zero = *self.zero.get_or_insert(now);
        let passed = seconds(zero, now);
        let ahead = self.sent - passed;
        if is_first {
            self.most = [ahead; 2];
            self.until = passed + 1.0;
        } else if passed >= self.until {
            self.most = [self.most[1], ahead];
            self.until = passed + 1.0;
        }
        self.most[1] = self.most[1].max(ahead);
        let most = self.most[0].max(self.most[1]);
        if (most - self.ahead).abs() > NEAR {
            self.ahead = most;
        }
    }

    /// The device took so many frames.
    pub fn send(&mut self, count: usize, rate: u32) {
        self.sent += count as f64 / f64::from(rate.max(1));
    }

    /// How many frames are between the next one and this moment. Less than 0 if it is over.
    pub fn wait(&self, at: Instant, rate: u32) -> i64 {
        let place = self.zero.map_or(0.0, |zero| seconds(zero, at)) + self.ahead;
        ((place - self.sent) * f64::from(rate)).round() as i64
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const RATE: u32 = 48000;

    #[test]
    fn a_steady_device_is_exact() {
        let (mut clock, start) = (Clock::default(), Instant::now());
        for piece in 0..1000 {
            clock.tick(start + Duration::from_millis(piece * 10));
            let at = start + Duration::from_millis(piece * 10 + 37);
            assert_eq!(clock.wait(at, RATE), 37 * 48);
            assert_eq!(clock.wait(start, RATE), -(piece as i64) * 480);
            clock.send(480, RATE);
        }
    }

    #[test]
    fn a_device_that_is_late_now_and_then_keeps_the_beat() {
        let (mut clock, start) = (Clock::default(), Instant::now());
        // It takes three pieces at once in the beginning, as devices with a buffer do.
        for _ in 0..3 {
            clock.tick(start);
            clock.send(480, RATE);
        }
        let mut places = Vec::new();
        for piece in 1..2000_u64 {
            // Up to 7 ms late, and never early.
            let late = piece * 7919 % 7001;
            clock.tick(start + Duration::from_micros(piece * 10_000 + late));
            // The same moment is always the same frame, whoever asks and when.
            let sent = (piece as i64 + 2) * 480;
            let at = start + Duration::from_secs(20);
            places.push(sent + clock.wait(at, RATE));
            clock.send(480, RATE);
        }
        // Once some pieces were asked for in time, nothing changes any more.
        let last = places[places.len() - 1];
        assert!(places[200..].iter().all(|place| *place == last));
        // Two pieces are always on their way.
        assert!((last - 20 * 48_000 - 960).abs() <= 96, "{last}");
    }

    #[test]
    fn a_device_that_stood_still_is_followed() {
        let (mut clock, start) = (Clock::default(), Instant::now());
        for piece in 0..600_u64 {
            // After three seconds it takes nothing for a tenth of one.
            let gap = if piece < 300 { 0 } else { 100 };
            let now = start + Duration::from_millis(piece * 10 + gap);
            clock.tick(now);
            if !(300..510).contains(&piece) {
                assert_eq!(clock.wait(now, RATE), 0, "at {piece}");
            }
            clock.send(480, RATE);
        }
    }
}
