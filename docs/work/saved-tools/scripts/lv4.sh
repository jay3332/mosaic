cd ~/mosaic-work/cards28
export RUST_BACKTRACE=0
cargo test -q -p mosaic_c --test library -- --ignored --test-threads 1 only_the_header 2>&1 | tail -14 | cut -c1-3000
d=$(ls -d ~/mosaic-work/target-cards28/tmp/library_Shared_false 2>/dev/null | head -1); echo "$d"
/usr/bin/grep -q shelf_new "$d/music.h" && clang -std=c11 -g -Wall -Wextra -Werror -I "$d" crates/mosaic_c/tests/library/use.c "$d/libmusic.so" -lm -lpthread -ldl -o "$d/use" && (LD_LIBRARY_PATH="$d" "$d/use" > "$d/said.txt"; echo "exit $?"; diff "$d/said.txt" crates/mosaic_c/tests/library/music.txt && echo same)
