//! A running program that is replaced by a changed one: state stays, and everything else is as if the new program had always run.

use std::rc::Rc;

use mosaic_interp::data::Data;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Given, Session, Setup};
use mosaic_interp::value::equal;
use mosaic_interp::{Code, Options, Value};
use mosaic_ir::Program;
use mosaic_scene::Size;

use crate::choices::Choices;
use crate::make::{Made, Of};
use crate::run::{HEIGHT, Stop, difference, dump, places, press, state};

/// A program that runs for a tool, and what it was made from.
struct Shown<'a> {
    session: Session,
    made: &'a Made,
}

impl<'a> Shown<'a> {
    /// Without values, the session makes some up.
    fn start(program: &Rc<Program>, made: &'a Made, start: &[Value]) -> Result<Self, Stop> {
        let comp = &made.program.comps[made.app];
        let props = made.start.iter().zip(start).map(|((cell, of), value)| {
            let name = comp.cells[*cell].name.to_string();
            (name, Given::Data(data(*of, value)))
        });
        let setup = Setup {
            component: Some(comp.name.to_string()),
            props: props.collect(),
            size: Size::new(400.0, HEIGHT),
            ..Setup::default()
        };
        let options = Options {
            step_limit: Some(6_000_000),
            ..Options::default()
        };
        let session = Session::start(program.clone(), Box::new(Memory::default()), setup, options)
            .map_err(|wrong| Stop::Trap(wrong.to_string()))?;
        let mut shown = Self { session, made };
        shown.settle()?;
        Ok(shown)
    }

    fn settle(&mut self) -> Result<(), Stop> {
        for _ in 0..500 {
            if let Some(trap) = self.session.stopped() {
                return Err(match trap.code() {
                    Code::Interrupted => Stop::Slow,
                    _ => Stop::Trap(format!("{trap:?}")),
                });
            }
            let Some(time) = self.session.next() else {
                return Ok(());
            };
            let wait = time - self.session.now();
            // What goes wrong is asked for above.
            let _ = self.session.advance(wait.max(1.0));
        }
        Err(Stop::Trap("it never rests".to_owned()))
    }

    fn click(&mut self, chosen: usize) -> Result<(), Stop> {
        let places = places(self.session.scene());
        if !places.is_empty() {
            for input in press(self.session.now(), places[chosen % places.len()]) {
                self.session.input(input);
            }
        }
        self.settle()
    }

    fn state(&mut self) -> Vec<Value> {
        state(self.session.scene(), self.made)
    }
}

/// How the first program goes on as the second one, and what is wrong with that. Nothing if the second one can't be shown like the first.
pub fn reload(
    [old, new]: [&Rc<Program>; 2],
    [old_made, new_made]: [&Made; 2],
    choices: &mut Choices,
) -> Result<Option<String>, Stop> {
    let mut shown = Shown::start(old, old_made, &[])?;
    for _ in 0..choices.below(6) {
        shown.click(choices.below(100))?;
    }
    let before = shown.state();
    if let Err(wrong) = shown.session.reload(new.clone()) {
        return Ok(Some(format!("it can't be replaced: {wrong}")));
    }
    shown.made = new_made;
    shown.settle()?;
    let after = shown.state();
    // Those that the changed program still has. States have the names `state0`, `state1`, and so on; the last two belong to the service.
    let split = before.len() - 2;
    let (states, service) = before.split_at(split);
    let types = old_made.start.iter().zip(&new_made.start);
    let kept = types.zip(states).zip(&after);
    let kept = kept.take(split.min(after.len() - 2));
    let mut kept =
        kept.map(|((((_, old), (_, new)), before), after)| old != new || equal(before, after));
    if !kept.all(|is_kept| is_kept) || !same(service, &after[after.len() - 2..]) {
        return Ok(Some(format!("the state was {before:?} and is {after:?}")));
    }
    let mut fresh = Shown::start(new, new_made, &after)?;
    for click in 0..=choices.below(4) {
        if click > 0 {
            let chosen = choices.below(100);
            shown.click(chosen)?;
            fresh.click(chosen)?;
        }
        let shown = dump(shown.session.scene());
        if let Some(message) = difference(&shown, &dump(fresh.session.scene())) {
            let message = format!("after {click} clicks, with the state {after:?}:\n{message}");
            return Ok(Some(message));
        }
    }
    let left = shown.session.runtime().remains();
    Ok((!left.is_empty()).then(|| format!("{left:?} are still there")))
}

fn same(a: &[Value], b: &[Value]) -> bool {
    let pairs = a.iter().zip(b);
    a.len() == b.len()
        && pairs
            .into_iter()
            .all(|(a, b)| mosaic_interp::value::equal(a, b))
}

fn data(of: Of, value: &Value) -> Data {
    match (of, value) {
        (Of::Ints, Value::List(items)) => {
            Data::List(items.iter().map(|item| data(Of::Int, &item)).collect())
        }
        (Of::Maybe, Value::None) => Data::None,
        (Of::Maybe, Value::Int(n)) => Data::Some(Box::new(Data::Int(*n))),
        (_, Value::Int(n)) => Data::Int(*n),
        (_, Value::Bool(value)) => Data::Bool(*value),
        (_, Value::Str(text)) => Data::Str(text.clone()),
        other => panic!("no state is {other:?}"),
    }
}
