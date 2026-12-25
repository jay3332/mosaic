//! Rules of the language that need a component to be seen, in the programs of the folder `language`.

use super::acted::start;

#[test]
fn what_is_in_an_optional_state_changes() {
    let source = include_str!("language/optional.mos");
    let mut view = start("optional.mos", source, "Editor", &[]);
    view.shows("draft: none");
    // Without a value, nothing is evaluated and nothing happens.
    view.act("click button \"both\"\nclick button \"next\"\nclick button \"add\"\nwait 2s");
    view.shows("draft: none");
    view.shows("last: -1");
    assert_eq!(view.printed(), [""; 0]);
    view.act("click button \"new\"\nclick button \"both\"\nclick button \"next\"");
    view.shows("draft: text line b!");
    view.shows("last: 1");
    assert_eq!(view.printed(), ["text", "line"]);
    // What changes while something is waited for stays.
    view.act("click button \"load\"\nclick button \"add\"\nclick button \"next\"\nwait 2s");
    view.shows("draft: loaded line,loaded b!!");
    view.shows("last: 100");
    // An argument changes the same value first.
    view.act("click button \"another\"");
    view.shows("draft: another line,loaded,line b!!");
}

#[test]
fn what_is_gone_by_then_does_not_come_back() {
    let source = include_str!("language/optional.mos");
    let mut view = start("optional.mos", source, "Editor", &[]);
    view.act("click button \"new\"\nclick button \"both\"\nclick button \"gone\"");
    view.shows("draft: none");
    view.shows("last: -1");
    view.act("click button \"new\"\nclick button \"gone, too\"");
    view.shows("draft: none");
    view.act("click button \"new\"\nclick button \"load\"\nclick button \"add\"\nclick button \"close\"\nwait 2s");
    view.shows("draft: none");
    view.act("click button \"load\"\nclick button \"new\"\nwait 2s");
    view.shows("draft: a  b");
}

#[test]
fn a_service_changes_what_is_in_its_optional() {
    let source = include_str!("language/optional.mos");
    let mut view = start("optional.mos", source, "Editor", &[]);
    view.shows("shared: shared");
    view.act("click button \"write\"");
    view.shows("shared: w w");
    view.act("click button \"close all\"");
    view.shows("shared: none");
}
