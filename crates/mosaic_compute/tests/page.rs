//! What `web/compute.js` tells a program about its card where no browser does what a test wants: `page.mjs` pretends to be one.

use std::process::Command;

#[test]
fn a_page_says_what_became_of_its_card() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page.mjs");
    match Command::new("node").arg(script).status() {
        Ok(status) => assert!(status.success()),
        Err(reason) => println!("skipped: there is no Node: {reason}"),
    }
}
