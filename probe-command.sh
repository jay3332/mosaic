cargo test -p mosaic_js --test library --no-run
ONLY=Scanner.read timeout -s KILL 100 cargo test -p mosaic_js --test library -- --nocapture json
exit 1
