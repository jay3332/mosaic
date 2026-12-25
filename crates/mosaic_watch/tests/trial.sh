#!/bin/bash
# All tests at once eight times, the times with few open files allowed, and all of it in a container on Linux.
set -u
cd "$(git rev-parse --show-toplevel)"
uname -a
find_test() { # name of the program, a test of it
  for file in $(find target -type f -name "$1-*" 2>/dev/null); do
    case "$file" in *.d|*.dSYM*|*.o|*.rlib|*.rmeta|*.pdb) continue ;; esac
    [ -x "$file" ] || continue
    if "$file" --list 2>/dev/null | grep -q "$2: test"; then echo "$file"; return; fi
  done
}
exe=$(find_test mosaic_watch tests::a_file_is_written)
latency=$(find_test latency single_files)
echo "executables $exe $latency"
bad=0
for i in 1 2 3 4 5 6 7 8; do
  "$exe" --test-threads=4 > again.txt 2>&1
  code=$?
  echo "all at once, $i: exit $code"
  if [ "$code" != 0 ]; then bad=$code; grep -v "\.\.\. ok" again.txt | tail -40; fi
done
echo "open files allowed: $(ulimit -n)"
(ulimit -n 256; echo "with 256:"; "$latency" single_files --nocapture; "$exe" --test-threads=1 2>&1 | tail -25)
if [ "$(uname)" = Linux ] && command -v docker > /dev/null; then
  mkdir -p image/tree/src/deep image/tree/src/other
  for name in mosaic.toml src/a.mos src/c.mos src/deep/b.mos src/other/e.mos; do echo one > image/tree/$name; done
  cp "$exe" image/unit; cp "$latency" image/latency
  printf 'FROM ubuntu:24.04\nCOPY tree /tree\nCOPY unit latency /\n' > image/Dockerfile
  docker build -q -t trial image
  docker run --rm trial sh -c 'stat -f -c "disk of the container: %T" /tree /tmp; /unit --test-threads=4 2>&1 | tail -25; MOSAIC_LAYER=/tree /latency a_layer_below --nocapture; GITHUB_ACTIONS=1 /latency single_files --nocapture'
fi
set -u
cd "$(git rev-parse --show-toplevel)"
python=$(command -v python3 || command -v python)
"$python" crates/mosaic_watch/tests/broken.py crates/mosaic_watch target/broken
exit 0
