//! Who in a program wants to know where the device is.

use mosaic_abi::{NoLocation, Place};

/// Everything in a program that wants to know where the device is. The device only measures as long as something waits, and only as exactly as the most
/// exact one needs it.
#[derive(Debug)]
pub struct Locator<T> {
    /// Who waits for the person's answer, if they still do, whether for an exact place, and why. The first one is asked for now.
    asking: Vec<(Option<T>, bool, String)>,
    is_asked: bool,
    /// Who waits for a place that was measured after a moment.
    waiting: Vec<(T, bool, f64)>,
    /// The last place, and whether an exact one was wanted.
    last: Option<(Place, bool)>,
    /// What the device does now, and how exactly.
    measures: Option<bool>,
    /// Whether it has found `last` since it does that. As long as it says nothing else, that is where it is.
    is_current: bool,
}

impl<T> Default for Locator<T> {
    fn default() -> Self {
        Self {
            asking: Vec::new(),
            is_asked: false,
            waiting: Vec::new(),
            last: None,
            measures: None,
            is_current: false,
        }
    }
}

impl<T> Locator<T> {
    /// Somebody wants to know whether the program may know it.
    pub fn ask(&mut self, who: T, exact: bool, reason: String) {
        self.asking.push((Some(who), exact, reason));
    }

    /// What the person is to be asked now: whether for an exact place, and why. One question comes after the other.
    pub fn question(&mut self) -> Option<(bool, &str)> {
        let (_, exact, reason) = self.asking.first()?;
        let is_new = !std::mem::replace(&mut self.is_asked, true);
        is_new.then_some((*exact, reason))
    }

    /// The person has answered. This is who has asked for that.
    pub fn answered(&mut self) -> Vec<T> {
        self.is_asked = false;
        let Some(&(_, asked, _)) = self.asking.first() else {
            return Vec::new();
        };
        let all = std::mem::take(&mut self.asking);
        let (done, rest): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|(_, exact, _)| *exact == asked);
        self.asking = rest;
        done.into_iter().filter_map(|(who, ..)| who).collect()
    }

    /// Waits for a place that was measured after `since`, in milliseconds since 1970. If there is one already, that is it, and nobody waits. An older one
    /// counts too while the device still measures, because a system can be silent about a device that lies still. Who has it already gives its time.
    pub fn wait(&mut self, who: T, exact: bool, since: f64) -> Option<Place> {
        if let Some((last, was_exact)) = self.last
            && (last.at > since || self.is_current && last.at < since)
            && (was_exact || !exact)
        {
            return Some(last);
        }
        self.waiting.push((who, exact, since));
        None
    }

    /// The device has found a place, or stops because it can't. This is who has waited for that.
    pub fn found(&mut self, found: Result<Place, NoLocation>) -> Vec<T> {
        let at = match found {
            Ok(place) => {
                self.last = Some((place, self.measures == Some(true)));
                self.is_current = self.measures.is_some();
                place.at
            }
            Err(_) => {
                self.measures = None;
                self.is_current = false;
                f64::INFINITY
            }
        };
        let all = std::mem::take(&mut self.waiting);
        let (done, rest) = all.into_iter().partition(|(_, _, since)| at > *since);
        self.waiting = rest;
        done.into_iter().map(|(who, ..)| who).collect()
    }

    /// What the device is to do from now on, if that is something new: measure, exactly or not, or stop. To be asked after everything that happens.
    pub fn change(&mut self, can_be_seen: bool) -> Option<Option<bool>> {
        let all = self.waiting.iter().map(|(_, exact, _)| *exact);
        let wanted = all.max().filter(|_| can_be_seen);
        if self.measures == wanted {
            return None;
        }
        self.measures = wanted;
        self.is_current = false;
        Some(wanted)
    }

    /// Those don't wait any more.
    pub fn forget(&mut self, is_gone: impl Fn(&T) -> bool) {
        // The first question has been asked, and its answer still comes.
        for (who, ..) in &mut self.asking {
            who.take_if(|who| is_gone(who));
        }
        self.waiting.retain(|(who, ..)| !is_gone(who));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(at: f64) -> Place {
        Place::checked(59.3, 18.1, 10.0, at).expect("a place")
    }

    #[test]
    fn a_place_goes_to_all_who_wait_for_it() {
        let mut all = Locator::default();
        assert_eq!(all.wait("a", false, 5.0), None);
        assert_eq!(all.wait("b", true, 20.0), None);
        assert_eq!(all.found(Ok(place(10.0))), ["a"]);
        // A new one counts at once, but not for somebody who needs it exactly.
        assert_eq!(all.wait("c", false, 5.0), Some(place(10.0)));
        assert_eq!(all.wait("d", true, 5.0), None);
        all.forget(|who| *who == "d");
        assert_eq!(all.found(Err(NoLocation::Refused)), ["b"]);
        assert!(all.found(Ok(place(30.0))).is_empty());
    }

    #[test]
    fn the_device_measures_only_for_somebody() {
        let mut all = Locator::default();
        assert_eq!(all.change(true), None);
        all.wait("a", false, 0.0);
        assert_eq!(all.change(true), Some(Some(false)));
        all.wait("b", true, 0.0);
        assert_eq!(all.change(true), Some(Some(true)));
        assert_eq!(all.change(true), None);
        assert_eq!(all.change(false), Some(None));
        assert_eq!(all.change(true), Some(Some(true)));
        all.forget(|who| *who == "b");
        assert_eq!(all.change(true), Some(Some(false)));
        assert_eq!(all.found(Err(NoLocation::Unavailable)), ["a"]);
        // It has stopped by itself.
        assert_eq!(all.change(true), None);
    }

    #[test]
    fn a_device_that_lies_still_is_where_it_was() {
        let mut all = Locator::default();
        all.wait("a", false, 0.0);
        all.change(true);
        assert_eq!(all.found(Ok(place(10.0))), ["a"]);
        // This one follows it, and has that place already.
        assert_eq!(all.wait("a", false, 10.0), None);
        assert_eq!(all.wait("b", false, 50.0), Some(place(10.0)));
        assert_eq!(all.change(true), None);
        // After a break it can be anywhere.
        all.change(false);
        all.change(true);
        assert_eq!(all.wait("b", false, 50.0), None);
    }

    #[test]
    fn one_question_comes_after_the_other() {
        let mut all = Locator::default();
        assert_eq!(all.question(), None);
        for (who, exact) in [("a", false), ("b", true), ("c", false)] {
            all.ask(who, exact, "why".to_owned());
        }
        assert_eq!(all.question(), Some((false, "why")));
        assert_eq!(all.question(), None);
        all.forget(|who| *who == "a");
        assert_eq!(all.answered(), ["c"]);
        assert_eq!(all.question(), Some((true, "why")));
        assert_eq!(all.answered(), ["b"]);
        assert_eq!(all.question(), None);
    }
}
