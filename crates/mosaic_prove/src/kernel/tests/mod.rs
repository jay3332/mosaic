//! Each part is compared with something simple that does the same slowly.

mod circuits;
mod code;
mod graphs;

/// How many random programs, graphs or questions to look at: `MOSAIC_PROVE_SEEDS`, or a number that doesn't take long.
fn seeds(usual: u64) -> u64 {
    let seeds = std::env::var("MOSAIC_PROVE_SEEDS").ok();
    seeds.and_then(|s| s.parse().ok()).unwrap_or(usual)
}
