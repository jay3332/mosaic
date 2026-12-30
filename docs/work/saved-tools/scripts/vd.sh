cd ~/mosaic-work/tests28; export CARGO_BUILD_JOBS=4
timeout 900 cargo test -p mosaic_c --test library a_program_in_c -- --ignored --test-threads 1 2>&1 | tail -40 | cut -c1-1500
