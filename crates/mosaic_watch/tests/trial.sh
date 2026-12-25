#!/bin/bash
# Whether all tests at once go well many times, and where it crashes if it does.
set -u
cd "$(git rev-parse --show-toplevel)"
uname -a
for file in $(find target -type f -name 'mosaic_watch-*' 2>/dev/null); do
  case "$file" in *.d|*.dSYM*|*.o|*.rlib|*.rmeta|*.pdb) continue ;; esac
  [ -x "$file" ] || continue
  if "$file" --list 2>/dev/null | grep -q 'tests::a_file_is_written: test'; then exe=$file; fi
done
echo "executable $exe"
bad=0
for i in 1 2 3 4 5 6 7 8; do
  echo "##### all at once, $i"
  "$exe" --test-threads=4 2>&1 | grep -v "\.\.\. ok" | tail -30
  code=${PIPESTATUS[0]}
  echo "exit $code"
  [ "$code" = 0 ] || bad=$code
done
if [ "$bad" -gt 128 ] && which lldb > /dev/null; then
  lldb -b -o run -k 'thread info' -k 'thread backtrace' -k quit -- "$exe" --test-threads=4 2>&1 | cut -c1-200 | tail -80
fi
true
