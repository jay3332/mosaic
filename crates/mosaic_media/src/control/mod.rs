//! Lock screens, media keys and the buttons of headphones: what they show, and what people ask for with them.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
pub(crate) mod apple;
#[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
mod linux;
#[cfg(windows)]
mod windows;

use std::ffi::c_void;
use std::fmt;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What somebody asks for outside the window. The system asks too: a call that comes in is [`Pause`](Self::Pause).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wish {
    /// Play.
    Resume,
    /// Don't play.
    Pause,
    /// Play or pause, whatever it doesn't do now.
    Toggle,
    /// End it.
    Stop,
    /// The next one in the queue.
    Next,
    /// The one before, or the beginning.
    Previous,
    /// Go to this place.
    Seek(Duration),
    /// Go so many seconds forward, or back if it is negative.
    Skip(f64),
    /// Show the window.
    Raise,
}

/// What the system shows of a player.
#[derive(Clone, PartialEq, Debug)]
pub struct Shown {
    /// What it is called.
    pub title: String,
    /// Who made it.
    pub by: String,
    /// What it is a part of.
    pub album: String,
    /// A picture as PNG or JPEG.
    pub cover: Option<Arc<[u8]>>,
    /// How long it is, if that is known. Without it, nobody can go to a place.
    pub length: Option<Duration>,
    /// Where it is now. The system goes on from there by itself.
    pub position: Duration,
    /// 1 for as fast as it was recorded.
    pub speed: f64,
    /// Whether it plays.
    pub is_running: bool,
    /// Whether something comes after it.
    pub has_next: bool,
    /// Whether something comes before it, or it can begin again.
    pub has_previous: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            title: String::new(),
            by: String::new(),
            album: String::new(),
            cover: None,
            length: None,
            position: Duration::ZERO,
            speed: 1.0,
            is_running: false,
            has_next: false,
            has_previous: false,
        }
    }
}

/// What the system has to know about the program.
#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    /// What people call it.
    pub name: &'a str,
    /// Its identifier, such as `com.example.needle`.
    pub id: &'a str,
    /// On Windows the handle of its window. Without it, the first one that the calling thread has is taken. Elsewhere nothing is needed.
    pub window: Option<*mut c_void>,
}

/// What changed since the system was told last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Changed {
    /// Title, author, album or length: another recording.
    pub text: bool,
    pub cover: bool,
    /// The place isn't where it would be if it had just gone on.
    pub place: bool,
}

pub(crate) type Ask = Arc<dyn Fn(Wish) + Send + Sync>;

/// How a system shows it.
pub(crate) trait Panel {
    /// Shows this. It must not wait.
    fn show(&mut self, shown: &Shown, changed: Changed);

    /// Shows nothing any more.
    fn hide(&mut self);
}

/// For systems that have nothing like it.
struct Nowhere;

impl Panel for Nowhere {
    fn show(&mut self, _: &Shown, _: Changed) {}

    fn hide(&mut self) {}
}

/// The controls of one player outside the window. They belong to the thread that has the windows. On Apple's systems its loop
/// has to run, or nothing is shown and nobody can ask for anything.
///
/// On a phone, they also stop what other programs play as long as this one does. A player that shall be heard together with
/// others has no controls.
pub struct Controls {
    panel: Box<dyn Panel>,
    told: Option<(Shown, Instant)>,
}

impl fmt::Debug for Controls {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Controls")
            .field("told", &self.told)
            .finish_non_exhaustive()
    }
}

impl Controls {
    /// Nothing is shown before [`show`](Self::show). `ask` is called with what somebody wants, on any thread.
    pub fn new(program: Program<'_>, ask: impl Fn(Wish) + Send + Sync + 'static) -> Self {
        Self {
            panel: panel(program, Arc::new(ask)),
            told: None,
        }
    }

    /// Shows this, or nothing. It may be called as often as one likes: the system hears only of what it can't know, and that
    /// the time goes on isn't news.
    pub fn show(&mut self, shown: Option<&Shown>) {
        let Some(shown) = shown else {
            if self.told.take().is_some() {
                self.panel.hide();
            }
            return;
        };
        let now = Instant::now();
        if let Some(changed) = changed(self.told.as_ref(), shown, now) {
            self.panel.show(shown, changed);
            self.told = Some((shown.clone(), now));
        }
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        self.show(None);
    }
}

#[allow(unused_variables)]
fn panel(program: Program<'_>, ask: Ask) -> Box<dyn Panel> {
    #[cfg(all(unix, not(target_vendor = "apple"), not(target_os = "android")))]
    return Box::new(linux::Mpris::new(program, ask));
    #[cfg(target_vendor = "apple")]
    return Box::new(apple::NowPlaying::new(ask));
    #[cfg(target_os = "android")]
    return Box::new(android::Session::new(ask));
    #[cfg(windows)]
    if let Some(transport) = program
        .window
        .or_else(windows::own_window)
        .and_then(|window| windows::Transport::new(window, &ask))
    {
        return Box::new(transport);
    }
    #[allow(unreachable_code)]
    Box::new(Nowhere)
}

/// What is new, or nothing if the system knows it all.
fn changed(told: Option<&(Shown, Instant)>, shown: &Shown, now: Instant) -> Option<Changed> {
    /// How far the place may be from where it should be. The clocks of a computer and of its loudspeaker aren't the same.
    const NEAR: f64 = 0.5;
    let Some((old, then)) = told else {
        return Some(Changed {
            text: true,
            cover: true,
            place: true,
        });
    };
    let passed = match old.is_running {
        true => (now - *then).as_secs_f64() * old.speed,
        false => 0.0,
    };
    let expected = old.position.as_secs_f64() + passed;
    let expected = old
        .length
        .map_or(expected, |length| expected.min(length.as_secs_f64()));
    let names = |shown: &Shown| {
        (
            shown.title.clone(),
            shown.by.clone(),
            shown.album.clone(),
            shown.length,
        )
    };
    let changed = Changed {
        text: names(old) != names(shown),
        cover: old.cover != shown.cover,
        place: (shown.position.as_secs_f64() - expected).abs() > NEAR,
    };
    let state = |shown: &Shown| {
        (
            shown.speed,
            shown.is_running,
            shown.has_next,
            shown.has_previous,
        )
    };
    let is_new = changed.text || changed.cover || changed.place || state(old) != state(shown);
    is_new.then_some(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_news_are_told() {
        let start = Instant::now();
        let after = |seconds: f64| start + Duration::from_secs_f64(seconds);
        let at = |seconds: f64| Shown {
            title: "Coin".to_owned(),
            length: Some(Duration::from_secs(10)),
            position: Duration::from_secs_f64(seconds),
            is_running: true,
            ..Shown::default()
        };
        let told = (at(1.0), start);
        let news = |shown: &Shown, seconds| changed(Some(&told), shown, after(seconds));
        assert!(changed(None, &at(0.0), start).is_some_and(|new| new.text && new.cover));
        // The time goes on.
        assert_eq!(news(&at(4.0), 3.0), None);
        assert_eq!(news(&at(4.4), 3.0), None);
        // It doesn't go on after the end.
        assert_eq!(news(&at(10.0), 30.0), None);
        // Somebody went elsewhere, or it had to wait.
        let elsewhere = Changed {
            text: false,
            cover: false,
            place: true,
        };
        assert_eq!(news(&at(7.0), 3.0), Some(elsewhere));
        assert_eq!(news(&at(1.0), 3.0), Some(elsewhere));
        let paused = Shown {
            is_running: false,
            ..at(4.0)
        };
        let nothing = Changed {
            place: false,
            ..elsewhere
        };
        assert_eq!(news(&paused, 3.0), Some(nothing));
        // While it is paused, the time stands.
        let told = (paused.clone(), start);
        assert_eq!(changed(Some(&told), &paused, after(60.0)), None);
        let other = Shown {
            title: "Bell".to_owned(),
            ..at(4.0)
        };
        let another = Changed {
            text: true,
            ..nothing
        };
        assert_eq!(news(&other, 3.0), Some(another));
    }
}
