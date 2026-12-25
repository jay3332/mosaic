//! Long lists on graphics cards, and which place is chosen for which.

mod common;

use common::orders::{cards, is_real, shaders};
use common::{block_on, lists};

macro_rules! tests {
    ($($name:ident)*) => {
        $(#[test]
        fn $name() {
            let shaders = shaders();
            for (name, _, mut compute) in cards() {
                let is_card = is_real(&mut compute);
                block_on(lists::$name(name, is_card, &mut compute, &shaders));
            }
        })*
    };
}

tests! {
    long_lists_in_many_pieces
    the_first_item_that_stops
    loops_may_be_long
    structures_go_there_and_back
    the_most_arguments
    jobs_in_turns
    a_real_card_is_lost
    where_kernels_run
}

#[test]
fn numbers_are_those_of_the_shaders() {
    // `src/job.rs` looks for this number.
    assert_eq!(7, mosaic_shader::Stop::TooLong as u32);
    assert_eq!(lists::MOST_CARD_ROUNDS, mosaic_shader::MOST_CARD_ROUNDS);
}
