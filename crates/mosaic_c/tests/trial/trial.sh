#!/bin/bash
# How large the stacks of the generator must be in a debug build.
set -u
cd "$(git rev-parse --show-toplevel)"
here=crates/mosaic_c/tests/trial
gcc -shared -fPIC -O2 -o $here/tight.so $here/tight.c -ldl
example=$(ls -t $(find target -type f -perm -u+x -name 'build*' -path '*example*' ! -name '*.d') 2>/dev/null | head -1)
[ -n "$example" ] || example=$(find target -type f -perm -u+x -name 'build-*' | grep -v build-script | head -1)
echo "example $example" >&2
find target -type f -perm -u+x -name 'build*' | grep -v build-script | head -5 >&2
python3 -I $here/stack-example.py "$example" $here/programs develop balanced
python3 -I $here/stack-example.py "$example" $here/long-300 develop balanced
true
