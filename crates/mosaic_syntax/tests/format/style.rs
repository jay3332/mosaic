//! How each construct looks, compared with reviewed files in `tests/golden`.

use crate::check::must_hold;
use crate::common::golden;

/// Programs and their formatted form.
#[test]
fn style() {
    golden("format.txt", |source| must_hold("style", source));
}

/// What doesn't fit on a line.
#[test]
fn long() {
    golden("format_long.txt", |source| must_hold("long", source));
}

/// Where comments go.
#[test]
fn comments() {
    golden("format_comments.txt", |source| {
        must_hold("comments", source)
    });
}
