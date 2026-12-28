//! The day that it is at a place, for whoever runs a program that shows the date.

/// How many ms a day has.
const LENGTH: i64 = 86_400_000;

/// A day by the clocks of a place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Day {
    /// Another day has another number.
    pub number: i64,
    /// In how many ms to look again: then the next day begins, or in the few places where clocks are changed at midnight, it may.
    pub left: f64,
}

impl Day {
    /// The day at a moment, in ms since 1970. `offset` says how far the clocks are from UTC at a moment, in ms.
    pub fn at(moment: f64, offset: impl Fn(f64) -> f64) -> Self {
        let now = offset(moment);
        let number = ((moment + now) as i64).div_euclid(LENGTH);
        let next = ((number + 1) * LENGTH) as f64;
        let ends = [now, offset(next - now)].map(|offset| next - offset - moment);
        let ends = ends.into_iter().filter(|left| *left > 0.0);
        Self {
            number,
            left: ends.fold(LENGTH as f64, f64::min),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Day;

    const HOUR: f64 = 3_600_000.0;

    #[test]
    fn a_day_ends_at_midnight() {
        let day = |moment, offset| Day::at(moment, |_| offset);
        assert_eq!(
            day(0.0, 0.0),
            Day {
                number: 0,
                left: 24.0 * HOUR
            }
        );
        assert_eq!(
            day(23.0 * HOUR, 0.0),
            Day {
                number: 0,
                left: HOUR
            }
        );
        assert_eq!(
            day(23.0 * HOUR, HOUR),
            Day {
                number: 1,
                left: 24.0 * HOUR
            }
        );
        assert_eq!(
            day(HOUR, -2.0 * HOUR),
            Day {
                number: -1,
                left: HOUR
            }
        );
    }

    #[test]
    fn clocks_can_change_on_the_way() {
        // An hour is left out at 2 o'clock.
        let forward = |at: f64| if at < 2.0 * HOUR { 0.0 } else { HOUR };
        assert_eq!(Day::at(HOUR, forward).left, 22.0 * HOUR);
        // At midnight it is 11 o'clock in the evening again.
        let back = |at: f64| if at < 24.0 * HOUR { 0.0 } else { -HOUR };
        assert_eq!(
            Day::at(23.0 * HOUR, back),
            Day {
                number: 0,
                left: HOUR
            }
        );
        assert_eq!(
            Day::at(24.0 * HOUR, back),
            Day {
                number: 0,
                left: HOUR
            }
        );
        assert_eq!(Day::at(25.0 * HOUR, back).number, 1);
    }
}
