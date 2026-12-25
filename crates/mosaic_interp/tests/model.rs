//! The scenarios of the executable model in `spec/model` print the same here.

mod common;

macro_rules! scenarios {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            common::check(stringify!($name), include_str!(concat!("../../../spec/model/scenarios/", stringify!($name), ".mos")));
        })*
    };
}

scenarios! {
    a_height_that_nobody_uses
    a_root_that_is_replaced
    a_rule_in_a_view_that_is_given
    await_that_does_not_wait
    branches_that_depend_on_the_width
    callback_after_the_end
    cancel_from_the_inside_out
    child_that_tells_its_parent_at_once
    children_of_something_that_closes
    disappearing_changes_what_comes_later
    event_for_something_that_is_gone
    gone_before_it_appears
    items_of_a_list
    load_of_a_load
    load_that_counts_its_runs
    load_that_never_waits
    mount_changes_state
    mounts_that_never_end
    order_of_making_and_removing
    reload_in_a_defer
    reload_while_loading
    removed_while_another_is_ready
    replaced_services_see_each_other
    services_around_services
    services_take_their_places
    sizes_that_depend_on_sizes
    sizes_that_never_settle
    sleeping_for_no_time
    sleeping_for_no_time_in_a_test
    tasks_of_a_service
    tasks_of_the_removed
    the_end_of_the_program
    the_time_between_two_frames
    two_awaits_in_one_turn
    watch_nan
    watch_never_settles
    watch_order
    watch_there_and_back
    watch_writes_what_it_reads
}

/// `number` is an input of `content`, because `make` reads it. So the cell whose number becomes 30 starts again, which the log in the file
/// leaves out: there, the model was told that `content` has no inputs.
#[test]
fn things_that_wait_for_a_size() {
    let source = include_str!("../../../spec/model/scenarios/things_that_wait_for_a_size.mos");
    common::check(
        "things_that_wait_for_a_size",
        &source.replace("make cell 2\n*/", "make cell 2\nmake cell 30\n*/"),
    );
}

/// A new scenario belongs in the list above.
#[test]
fn every_scenario_is_here() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/model/scenarios");
    let names = std::fs::read_dir(folder)
        .expect("the scenarios")
        .map(|file| {
            file.expect("a file")
                .file_name()
                .into_string()
                .expect("a name")
        });
    let known = include_str!("model.rs");
    let missing: Vec<String> = names
        .filter(|name| !known.contains(name.trim_end_matches(".mos")))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}
