cargo test -p mosaic_js --test library --no-run
timeout 420 cargo test -p mosaic_js --test library -- --nocapture --test-threads 1 angles drawing words private_members
timeout 420 cargo test -p mosaic_js --test library -- --nocapture --test-threads 1 json
timeout 600 cargo test -p mosaic_js --test library -- --nocapture --test-threads 1 examples
exit 1
