//! Kernels that read all of a list, on graphics cards, and what the interpreter gives for the same.

mod common;

use common::orders::{cards, shader_of};
use common::whole::{self, Given, Tests, ints};
use mosaic_compute::{Arg, Compute, Kernel, Place, Shader};

fn make(_: &str, kernel: &mosaic_shader::Kernel) -> Shader {
    shader_of(kernel)
}

#[test]
fn every_item_reads_what_it_likes() {
    whole::every_item_reads_what_it_likes(cards(), &make);
}

/// Nothing to read is no reason for a card to refuse.
#[test]
fn an_empty_list_for_all() {
    let mut tests = Tests::new(&make);
    let given = [Given::Each(ints([4, 5])), Given::Whole(Vec::new())];
    let expected = tests.expected("nearest", &given).expect("it goes on");
    let shader = tests.shader("nearest", &given);
    let kernel = Kernel::new(shader, move |items, columns, out| {
        assert!(matches!(columns, [_, mosaic_compute::Column::Same([])]));
        out.copy_from_slice(&expected[items]);
        Ok(())
    });
    let mut compute = Compute::new();
    compute.only(Some(Place::Card));
    let args = vec![
        Arg::Each(compute.list(1, vec![4, 5])),
        Arg::Whole(compute.list(1, vec![])),
    ];
    let job = compute.over(&kernel, args).expect("equal counts");
    let found = compute.wait(job).and_then(|data| compute.read(&data));
    assert_eq!(found.expect("a result")[..], [u32::MAX; 2]);
}
