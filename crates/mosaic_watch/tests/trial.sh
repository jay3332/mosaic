#!/bin/bash
# Which test crashes on macOS, and where.
set -u
cd "$(git rev-parse --show-toplevel)"
sw_vers; uname -m
# Finds the tests of the crate, which cargo has built already.
for file in $(find target -type f -name 'mosaic_watch-*' -perm -u+x 2>/dev/null); do
  case "$file" in *.d|*.dSYM*|*.o|*.rlib|*.rmeta) continue ;; esac
  if "$file" --list 2>/dev/null | grep -q 'tests::a_file_is_written: test'; then exe=$file; fi
done
echo "executable $exe"
for test in $("$exe" --list 2>/dev/null | sed -n 's/: test$//p'); do
  echo "##### $test"
  perl -e 'alarm 90; exec @ARGV' "$exe" --exact "$test" --nocapture 2>&1 | tail -25
  echo "exit ${PIPESTATUS[0]}"
done
for i in 1 2 3 4; do
  echo "##### all at once, $i"
  perl -e 'alarm 200; exec @ARGV' lldb -b -o run -k 'thread info' -k 'bt all' -k 'register read' -k quit -- "$exe" --test-threads=4 2>&1 | tail -150
done
true
