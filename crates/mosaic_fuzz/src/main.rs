//! `mosaic-fuzz`: writes random programs and compares the parts of Mosaic on them.

use std::process::ExitCode;

fn main() -> ExitCode {
    mosaic_fuzz::command::main(std::env::args().skip(1).collect())
}
