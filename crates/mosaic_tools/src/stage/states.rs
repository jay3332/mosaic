//! The answer of `mosaic state`: what components and services have.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_interp::tools::{Action, Given};
use mosaic_live::{Cell, CellKind, Instance, Lost, Program, Question, Stop};

use super::notes::{stop_json, stop_text};
use super::seen::OLD;
use super::{Steps, Told};
use crate::answer::{Answer, Exit, Failure};
use crate::live::{self, read_value};
use crate::report::count;
use crate::style::{Style, printable};

/// The longest value that is shown whole if there are several components, and if there is one. Whoever asks for one state gets all of it.
const LONG: usize = 90;
const LONGER: usize = 400;

/// Of a component that is there many times, so many are shown.
const SAME: usize = 20;

/// What components and services of a program have at one moment.
#[derive(Clone, Debug)]
pub struct States {
    /// What the program is called.
    pub name: String,
    /// Services, then components in the order of the screen.
    pub instances: Vec<Instance>,
    /// How many more of them there are.
    pub left_out: u32,
    /// The files have been changed since, but have mistakes now, so this is a program that runs on as it was before.
    pub is_old: bool,
    /// Why the program has stopped.
    pub stop: Option<Stop>,
    /// The longest value that is written whole for people. Programs always get all of it.
    pub longest: usize,
}

impl States {
    /// What everything with a name has: `Row`, `Row[2]`, a whole path such as `App/Page/[2]/Row`, or one state of it, as in `Row[2].draft`.
    /// Without a name, it is everything in the program itself that has a state.
    ///
    /// # Errors
    /// When nothing is called that, or a program that is running doesn't answer.
    pub fn of(program: &mut dyn Program, name: &str) -> Result<Self, Failure> {
        let mut states = Self::ask(program, name).map_err(live::failure)?;
        if !states.instances.is_empty() || name.is_empty() {
            return Ok(states);
        }
        if let Some((component, cell)) = name.rsplit_once('.') {
            states = Self::ask(program, component).map_err(live::failure)?;
            for instance in &mut states.instances {
                instance.cells.retain(|one| one.name == cell);
            }
            states.instances.retain(|one| !one.cells.is_empty());
            if states.instances.len() == 1 {
                states.longest = usize::MAX;
            }
        }
        if !states.instances.is_empty() {
            return Ok(states);
        }
        let all = Self::ask(program, "").map_err(live::failure)?.instances;
        let failure = Failure::usage(format!(
            "nothing that is shown and has a state is called `{name}`"
        ));
        let mut names: Vec<&str> = all.iter().map(|one| component(&one.name)).collect();
        names.dedup();
        Err(match names.is_empty() {
            true => failure.hint("No component of this program has a state now."),
            false => failure.hint(format!("There is `{}`.", names.join("`, `"))),
        })
    }

    fn ask(program: &mut dyn Program, name: &str) -> Result<Self, Lost> {
        let moment = program.ask(&Question {
            state: Some(name.to_owned()),
            ..Question::default()
        })?;
        Ok(Self {
            name: super::heading(&moment),
            longest: match moment.state.len() {
                1 => LONGER,
                _ => LONG,
            },
            instances: moment.state,
            left_out: moment.state_left_out,
            is_old: moment.is_old,
            stop: moment.stop,
        })
    }

    /// What to do for `filter = .mine`, with the name of its component beside it, or for `Board.filter = .mine`. Without either, it is the only
    /// component that has such a state, or a property of the component that is shown.
    ///
    /// # Errors
    /// When this doesn't say what to set, or several components have it.
    pub fn set(
        program: &mut dyn Program,
        component: Option<&str>,
        text: &str,
    ) -> Result<Steps, Failure> {
        let example = "Write it like `mosaic state 1 Board 'filter = .mine'`.";
        let Some((cell, value)) = text.split_once('=') else {
            let failure = Failure::usage(format!("`{text}` doesn't say what to set"));
            return Err(failure.hint(example));
        };
        let (cell, value) = (cell.trim(), value.trim());
        let value = read_value(value).map_err(|why| Failure::usage(why).hint(example))?;
        let name = match component {
            Some(component) => format!("{component}.{cell}"),
            None if cell.contains('.') => cell.to_owned(),
            None => {
                let all = Self::ask(program, "").map_err(live::failure)?.instances;
                let is_it = |one: &Cell| one.name == cell && one.kind == CellKind::State;
                let having = all.iter().filter(|one| one.cells.iter().any(is_it));
                match having.collect::<Vec<_>>()[..] {
                    [] => cell.to_owned(),
                    [one] => format!("{}.{cell}", one.path),
                    [first, .., last] => {
                        let failure =
                            Failure::usage(format!("several components have a state `{cell}`"));
                        let hint = format!(
                            "Say which one, from `{}` to `{}`: `Board 'filter = .mine'`.",
                            first.name, last.name
                        );
                        return Err(failure.hint(hint));
                    }
                }
            }
        };
        let text = format!("set {name} {value}");
        let action = Action::Set(name, Given::Json(value));
        Ok(Steps {
            all: vec![Told { action, text }],
        })
    }
}

/// `Row` for `Row[2]`.
fn component(name: &str) -> &str {
    name.split('[').next().unwrap_or(name)
}

fn line(cell: &Cell, longest: usize, style: Style) -> String {
    let kind = match cell.kind {
        CellKind::State => String::new(),
        kind => format!("{} ", kind.name()),
    };
    let is_long = cell.value.chars().nth(longest).is_some();
    let value = match is_long {
        true => cell.value.chars().take(longest).chain(['…']).collect(),
        false => cell.value.clone(),
    };
    let items = match cell.count {
        Some(items) if is_long || items > 3 => style.dim(&format!("  {}", count(items, "item"))),
        _ => String::new(),
    };
    let (name, value) = (printable(&cell.name), printable(&value));
    format!("  {}{name} = {value}{items}\n", style.dim(&kind))
}

impl Answer for States {
    fn text(&self, style: Style) -> String {
        let mut out = format!("{}\n", style.bold(&printable(&self.name)));
        if self.is_old {
            out.push_str(&format!("{OLD}\n"));
        }
        for same in self
            .instances
            .chunk_by(|a, b| component(&a.name) == component(&b.name))
        {
            // A few more are no longer than saying so.
            let shown = if same.len() > SAME + 5 {
                SAME
            } else {
                same.len()
            };
            for instance in &same[..shown] {
                out.push_str(&format!("{}\n", printable(&instance.name)));
                let cells = instance.cells.iter();
                cells.for_each(|cell| out.push_str(&line(cell, self.longest, style)));
            }
            if let Some(last) = same[shown..].last() {
                let more = same.len() - shown;
                let text = format!("… {more} more to {}", printable(&last.name));
                out.push_str(&format!("{}\n", style.dim(&text)));
            }
        }
        if self.instances.is_empty() {
            out.push_str("  nothing has a state\n");
        }
        if self.left_out > 0 {
            out.push_str(&format!("{} more not shown\n", self.left_out));
        }
        if let Some(stop) = &self.stop {
            out.push_str(&stop_text(stop, style));
        }
        out
    }

    fn json(&self) -> Json {
        let cell = |cell: &Cell| {
            let mut fields = vec![
                ("name".to_owned(), Json::from(cell.name.as_str())),
                ("kind".into(), cell.kind.name().into()),
                ("type".into(), cell.ty.as_str().into()),
                ("value".into(), cell.value.as_str().into()),
            ];
            fields.extend(
                cell.count
                    .map(|count| ("count".into(), (count as u64).into())),
            );
            Json::Obj(fields)
        };
        let instance = |one: &Instance| {
            obj! {
                "name" => one.name.as_str(),
                "path" => one.path.as_str(),
                "has" => Json::Arr(one.cells.iter().map(cell).collect()),
            }
        };
        let mut fields = vec![
            ("ok".to_owned(), Json::from(self.exit() == Exit::Fine)),
            ("name".into(), self.name.as_str().into()),
            (
                "states".into(),
                Json::Arr(self.instances.iter().map(instance).collect()),
            ),
        ];
        fields.extend((self.left_out > 0).then(|| ("left_out".into(), self.left_out.into())));
        fields.extend(self.is_old.then(|| ("is_old".into(), true.into())));
        let stop = self.stop.as_ref();
        fields.extend(stop.map(|stop| ("stopped".into(), stop_json(stop))));
        Json::Obj(fields)
    }

    fn exit(&self) -> Exit {
        match self.stop {
            Some(_) => Exit::Problem,
            None => Exit::Fine,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Workspace;
    use crate::stage::{Attempt, Stage, Subject, Surroundings};

    const BOARD: &str = "\
enum Filter { case all  case mine }
struct Card { title: string  tags: List<string> }
service todos {
  state left = 3
}
export component Board {
  consume todos
  property title: string
  state filter: Filter = .mine
  state cards: List<Card> = [Card(title: \"a\", tags: []), Card(title: \"b\", tags: [\"x\"])]
  state chosen: int? = none
  Column {
    Text(\"$title ${todos.left} ${cards.count}\")
    if filter == .all { Text(\"everything\") }
    for card in cards key card.title { Row(card: card) }
  }
}
component Row {
  property card: Card
  state draft = \"\"
  Text(\"${card.title}$draft\")
}
";

    fn stage() -> Stage {
        stage_of("Mine")
    }

    fn stage_of(title: &str) -> Stage {
        let mut workspace = Workspace::in_memory("app");
        workspace.set_modules(&[("board.mos", BOARD)]);
        let subject = Subject::find(&workspace, "Board").unwrap();
        let props = format!("{{\"title\": \"{title}\"}}");
        let around = Surroundings::read([("props", props.as_str())]).unwrap();
        Stage::open(&workspace, &subject, &around[0]).unwrap()
    }

    fn text(name: &str) -> String {
        States::of(&mut stage(), name)
            .unwrap()
            .text(Style::default())
    }

    #[test]
    fn everything_with_a_state_is_told() {
        let text = text("");
        assert_eq!(
            text,
            "\
Board
todos
  left = 3
Board
  property title = \"Mine\"
  filter = .mine
  cards = [Card(title: \"a\", tags: []), Card(title: \"b\", tags: [\"x\"])]
  chosen = none
Row[\"a\"]
  property card = Card(title: \"a\", tags: [])
  draft = \"\"
Row[\"b\"]
  property card = Card(title: \"b\", tags: [\"x\"])
  draft = \"\"
"
        );
    }

    #[test]
    fn a_name_finds_what_it_means() {
        assert_eq!(text("Board.filter"), "Board\nBoard\n  filter = .mine\n");
        assert!(text("Row[\"b\"]").contains("title: \"b\""));
        assert!(!text("Row[\"b\"]").contains("title: \"a\""));
        assert_eq!(text("Row").matches("draft").count(), 2);
        let path = States::of(&mut stage(), "Row[\"b\"]").unwrap().instances[0]
            .path
            .clone();
        assert_eq!(text(&path), text("Row[\"b\"]"));
        // Long values are only whole for whoever asks for one.
        let long = "x".repeat(LONGER + 1);
        let shown = |name: &str| {
            let states = States::of(&mut stage_of(&long), name).unwrap();
            states.text(Style::default()).contains(&long)
        };
        assert!(!shown("Board") && shown("Board.title"));
        let failure = States::of(&mut stage(), "Bord").unwrap_err();
        assert!(
            failure.hints[0].contains("`todos`, `Board`, `Row`"),
            "{failure:?}"
        );
    }

    /// What `state` shows can be written back, and it is the same as with an action.
    #[test]
    fn states_are_set_as_they_are_written() {
        let tried = |component: Option<&str>, set: &str| {
            let mut stage = stage();
            let steps = States::set(&mut stage, component, set).unwrap();
            let mut attempt = Attempt::on(stage);
            attempt.act_all(&steps, false);
            attempt.end().text(Style::default())
        };
        for (component, set) in [
            (Some("Board"), "filter = .all"),
            (None, "Board.filter = .all"),
            (None, "filter = .all"),
        ] {
            let text = tried(component, set);
            assert!(text.contains("Board.filter: .mine -> .all"), "{text}");
            assert!(text.contains("\"everything\""), "{text}");
        }
        let cards = "cards = [Card(title: \"c\", tags: [\"y\", \"z\"])]";
        let text = tried(Some("Board"), cards);
        assert!(text.contains("\"c\"") && !text.contains("can't"), "{text}");
        let text = tried(Some("Board"), "chosen = 7");
        assert!(text.contains("Board.chosen: none -> 7"), "{text}");
        let text = tried(Some("todos"), "left = 2");
        assert!(
            text.contains("todos.left: 3 -> 2") && text.contains("Mine 2 2"),
            "{text}"
        );
        let text = tried(Some("Row[\"b\"]"), "draft = \"!\"");
        assert!(text.contains("\"b!\""), "{text}");
        // Properties are the program's own, but for those of what is shown by itself.
        let text = tried(None, "title = \"Yours\"");
        assert!(text.contains("Yours 3 2"), "{text}");
        for (component, set, expected) in [
            (
                Some("Row"),
                "draft = \"!\"",
                "2 components are called `Row`, from `Row[\"a\"]` to `Row[\"b\"]`",
            ),
            (
                Some("Board"),
                "color = 1",
                "`Board` has no state `color`. It has `filter`, `cards`, `chosen`",
            ),
            (
                Some("Bord"),
                "filter = .all",
                "nothing on the screen is called `Bord`",
            ),
            (Some("Board"), "filter = 3", "this can't be `filter`"),
        ] {
            let text = tried(component, set);
            assert!(text.contains(expected), "{text}");
        }
    }
}
