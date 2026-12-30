//! What a person is asked about a criterion, and what in the program that is about.

/// What in a program a question is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum About {
    /// All that is shown.
    All,
    /// The places that use one of these from the library. Without one, there is nothing to ask.
    Uses(&'static [&'static str]),
    /// The places that use one of the first from the library, or have a property with one of the second names.
    UsesOrWords(&'static [&'static str], &'static [&'static str]),
    /// The places that listen to one of these events, or have a property with this name.
    Words(&'static [&'static str]),
    /// Programs in Mosaic can't have it.
    Nothing(&'static str),
}

/// A question that only a person can answer, with yes if all is well.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Question {
    /// The number of the criterion.
    pub number: &'static str,
    /// The question.
    pub ask: &'static str,
    /// What it is about.
    pub about: About,
}

const fn ask(number: &'static str, ask: &'static str, about: About) -> Question {
    Question { number, ask, about }
}

/// What makes pictures while a program runs. What these show was looked at.
pub(super) const DRAWN: &[&str] = &["Canvas", "frame"];

/// What shows a film, and what could.
const FILMS: About = About::Uses(&["Video", "player"]);
const FIELDS: &[&str] = &[
    "Field",
    "TextField",
    "TextArea",
    "SearchField",
    "NumberField",
    "AmountField",
    "CodeField",
    "DateField",
    "DateRangeField",
    "TimeField",
    "TextInput",
    "Select",
    "Combobox",
    "ChipField",
    "ColorField",
    "Checkbox",
    "RadioGroup",
];
const PRESSED: &[&str] = &["pointer_down", "pointer_move", "pointer_up"];

/// Every criterion that the compiler doesn't decide has one. Whatever `mosaic audit` learns to test needs none any more, but is asked
/// as long as the program can't run.
#[rustfmt::skip]
pub(super) const QUESTIONS: &[Question] = &[
    ask("1.1.1", "Does the label of every picture and icon say what somebody who sees it learns from it, and has what is only decoration none?", About::Uses(&["Image", "Icon", "Avatar", "Canvas", "Chart", "Sparkline", "Donut", "IconButton"])),
    ask("1.2.1", "Is there a text for everything that is only heard or only seen?", About::Uses(&["Video", "player", "sounds"])),
    ask("1.2.2", "Do all films have captions that say what is said and heard?", FILMS),
    ask("1.2.3", "Is there a description or a text for what films show?", FILMS),
    ask("1.2.4", "Do live broadcasts have captions?", FILMS),
    ask("1.2.5", "Do films have a spoken description?", FILMS),
    ask("1.3.1", "Is everything that looks like a heading, a list or a table one, with `Heading`, `RowList` or `Table`, and does every field have its label?", About::All),
    ask("1.3.2", "Does it make sense when it is read in the order of the source, also where `z` or `Layer` changes what lies where?", About::All),
    ask("1.3.3", "Do texts name what they mean, and not only its shape, color, place or sound, as \"the round button on the right\" does?", About::All),
    ask("1.3.4", "Does everything work in both orientations?", About::Nothing("no program can lock the orientation")),
    ask("1.3.5", "Do fields that ask for something about the person, such as a name or an address, have the `input` for it, such as `.postal_code`?", About::Uses(FIELDS)),
    ask("1.4.1", "Is there a text, an icon or a shape wherever a color means something?", About::All),
    ask("1.4.4", "Can everything still be read and used with text at 200%?", About::All),
    ask("1.4.5", "Are there no pictures of text, but for logos?", About::Uses(&["Image", "Canvas"])),
    ask("1.4.12", "Can everything still be read with 1.5 times the space between lines, and more between letters and words?", About::All),
    ask("1.4.13", "Does what appears under the mouse or with the focus stay while the mouse is on it, and does Escape close it?", About::Uses(&["Tooltip", "Popover", "Layer"])),
    ask("2.1.1", "Can everything be done with the keyboard alone?", About::All),
    ask("2.1.2", "Can the keyboard leave everything that it gets into?", About::All),
    ask("2.1.4", "Do shortcuts of one letter only work where the focus is, or can people turn them off?", About::Words(&["key_down", "shortcut", "shortcuts", "command", "commands"])),
    ask("2.2.1", "Can people turn off or extend every limit of time?", About::Uses(&["Countdown", "sleep"])),
    ask("2.2.2", "Can people stop what moves or changes by itself for more than 5 seconds?", About::Uses(&["Countdown", "sleep", "frame", "Canvas"])),
    ask("2.3.1", "Does nothing flash more than three times in a second?", About::Uses(&["Canvas", "frame", "Video", "player"])),
    ask("2.4.1", "Is there a way past what every page repeats, such as headings, or `Page` with its parts?", About::Uses(&["Router", "NavItem", "SidebarLayout"])),
    ask("2.4.2", "Does the title of every page and window say what it is about?", About::All),
    ask("2.4.3", "Does Tab go through everything in an order that makes sense, also after something has opened or closed?", About::All),
    ask("2.4.4", "Does every link say where it goes, by itself or with the text around it?", About::UsesOrWords(&["Link", "NavItem", "Breadcrumbs"], &["href"])),
    ask("2.4.5", "Is there more than one way to every page, such as a menu and a search?", About::Uses(&["Router"])),
    ask("2.4.6", "Do headings and labels say what follows?", About::All),
    ask("2.4.11", "Is what has the focus never hidden behind something else?", About::All),
    ask("2.5.1", "Can everything that needs a path or several fingers be done with one press as well?", About::Words(&["pointer_move", "drag"])),
    ask("2.5.2", "Can a press that was a mistake be taken back by letting go somewhere else?", About::Words(PRESSED)),
    ask("2.5.4", "Can what is done by moving the device be done with controls?", About::Nothing("no program learns how the device moves")),
    ask("3.1.2", "Are there no parts in another language, or do they say which with `lang`?", About::All),
    ask("3.2.1", "Does nothing open or go somewhere else only because it gets the focus?", About::Words(&["focus"])),
    ask("3.2.2", "Does nothing go somewhere else only because a value changes, unless that was said before?", About::Uses(FIELDS)),
    ask("3.2.3", "Is what helps to find the way in the same order on every page?", About::Uses(&["Router", "NavItem", "Tabs", "SidebarLayout"])),
    ask("3.2.4", "Does what does the same have the same name and icon everywhere?", About::All),
    ask("3.2.6", "Is help, such as an address or a chat, in the same place on every page, if there is any?", About::Uses(&["Router"])),
    ask("3.3.1", "Does a text say which field is wrong, and why?", About::Uses(FIELDS)),
    ask("3.3.2", "Do fields say what belongs into them, also the form, such as that of a date?", About::Uses(FIELDS)),
    ask("3.3.3", "Do messages about mistakes say how to correct them, where that is known?", About::Uses(FIELDS)),
    ask("3.3.4", "Can people check, correct or take back what binds them, costs money, or changes or deletes their data?", About::All),
    ask("3.3.7", "Does nobody have to enter the same thing twice in one go?", About::Uses(FIELDS)),
    ask("3.3.8", "Can people sign in without a puzzle and without knowing something by heart, such as with a password manager?", About::Uses(FIELDS)),
    ask("4.1.3", "Is what appears without the focus, such as \"Saved\" or a number of results, said with `live`?", About::All),
];

/// The same question about places that listen to a drag, while other things in the window can be done with the keyboard.
pub(super) const PULLED: &str = "Is there a button or a key for everything that is done here by pulling, or is it a drawing by hand, which needs none?";

/// The question about a criterion.
pub(super) fn about(number: &str) -> Option<&'static Question> {
    QUESTIONS.iter().find(|question| question.number == number)
}

#[cfg(test)]
mod tests {
    use mosaic_check::codes::wcag::{By, CRITERIA};

    use super::*;

    #[test]
    fn each_criterion_has_its_question() {
        for one in CRITERIA {
            let is_asked = about(one.number).is_some();
            assert_eq!(is_asked, one.by != By::Compiler, "{}", one.number);
        }
        for question in QUESTIONS {
            let is_known = CRITERIA.iter().any(|one| one.number == question.number);
            assert!(is_known, "{}", question.number);
            assert!(question.ask.ends_with('?'), "{}", question.number);
        }
    }

    /// A name that the library doesn't have would never find anything.
    #[test]
    fn the_library_has_what_they_are_about() {
        use mosaic_check::DefinitionKind;

        let mut workspace = crate::Workspace::in_memory("app");
        workspace.set_modules(&[("main.mos", "export component App { Text(\"a\") }\n")]);
        let index = &workspace.checked().index;
        for question in QUESTIONS {
            let (About::Uses(names) | About::UsesOrWords(names, _)) = question.about else {
                continue;
            };
            for name in names {
                let mut all = index.definitions.iter();
                let is_there = all.any(|one| {
                    one.name == *name
                        && matches!(
                            one.kind,
                            DefinitionKind::Component
                                | DefinitionKind::Func
                                | DefinitionKind::Opaque
                                | DefinitionKind::Service
                                | DefinitionKind::Struct
                        )
                });
                assert!(is_there, "{name} of {}", question.number);
            }
        }
    }
}
