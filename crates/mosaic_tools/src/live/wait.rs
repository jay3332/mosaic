//! Waiting for something in a program: what a tool asks for, and what it hears of what goes on there.

use mosaic_interp::tools::{Awaited, Goes, Going, Lookout, Session};
use mosaic_live::{Open, Until, Wait, Waited};

use super::Origin;

/// So many things that go on are told. A list can have thousands.
const MOST: usize = 20;

/// Begins to wait at the time `now`. Nothing if somebody only wants time to pass.
pub fn lookout(wait: &Wait, now: f64) -> Option<Lookout> {
    let what = match &wait.until {
        Until::Over => return None,
        Until::Idle => Awaited::Idle,
        Until::Text(text) => Awaited::Text(text.clone()),
        Until::Gone(text) => Awaited::Gone(text.clone()),
    };
    Some(Lookout::new(what, now, wait.within, wait.gives_up))
}

/// What came of waiting. `asked` says what a request with a number is for, and `pictures` are on their way.
pub fn waited(
    session: &mut Session,
    origin: Origin<'_>,
    waited: mosaic_interp::tools::Waited,
    asked: &dyn Fn(u64) -> Option<String>,
    pictures: Vec<String>,
) -> Waited {
    let mut going = waited.going;
    // What somebody still waits for goes first.
    going.sort_by_key(|one| one.is_endless);
    let pictures = pictures.into_iter().map(|what| Open {
        kind: "picture".to_owned(),
        what,
        ..Open::default()
    });
    let mut open: Vec<Open> = pictures.collect();
    open.extend(
        going
            .into_iter()
            .map(|one| tell(session, origin, one, asked)),
    );
    let open_left_out = open.len().saturating_sub(MOST);
    open.truncate(MOST);
    Waited {
        time: waited.time,
        came: waited.came,
        view: waited.view.map(|view| view.to_u64()),
        open,
        open_left_out,
    }
}

fn tell(
    session: &mut Session,
    origin: Origin<'_>,
    going: Going,
    asked: &dyn Fn(u64) -> Option<String>,
) -> Open {
    // Where the program itself waits says most, also if the library does it for it.
    let is_own = |span: &&mosaic_base::Span| origin.is_own(**span);
    let places = &going.places;
    let mut place = places.iter().find(is_own).or(places.first()).copied();
    let (mut what, mut view) = (String::new(), None);
    let kind = match going.what {
        Goes::Timer => "timer",
        Goes::Frames => "frames",
        Goes::Work => "work",
        Goes::Answer(number) => {
            what = asked(number).unwrap_or_default();
            "request"
        }
        Goes::Motion(window, node) => {
            let now = session.window();
            if session.use_window(window) {
                let places = session.sources_of(node);
                place = places.iter().find(is_own).or(places.last()).copied();
                session.use_window(now);
            }
            view = (window == now).then(|| node.to_u64());
            "motion"
        }
        Goes::Pointer => "pointer",
        Goes::Change => "change",
    };
    Open {
        kind: kind.to_owned(),
        what,
        place: place.map(|span| origin.place(span)),
        view,
        due: going.due,
        every: going.every,
        times: going.times,
        is_endless: going.is_endless,
        more: going.count.saturating_sub(1),
    }
}
