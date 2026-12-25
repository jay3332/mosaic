UPDATE=1 cargo test -p mosaic_js --test golden
git diff -- crates/mosaic_js/tests/golden | head -200
timeout 600 cargo test -p mosaic_js --test library -- --test-threads 2 private_members words
exit 1
