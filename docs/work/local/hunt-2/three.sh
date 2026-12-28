#!/bin/bash
# What the interpreter, the stand-in for a browser and Chromium say about a program: three.sh <mosaic-fuzz> <file.mos>
# Two that differ from the interpreter mean the compiler, one means the stand-in or a rule that browsers have.
here=$(cd "$(dirname "$0")" && pwd)
export KEEP=$(mktemp -d)
"$1" try "$2" --parts interp > "$KEEP/interp.txt" 2>/dev/null
PATH=$here/bin:$PATH "$1" try "$2" --parts interp,page 2>&1 | grep -A3 "^page"
timeout 60 node "$here/real.mjs" "$KEEP/page" > "$KEEP/chromium.txt" 2>&1
timeout 60 node "$here/stand-in.mjs" "$KEEP/page" > "$KEEP/stand-in.txt" 2>&1
for other in chromium stand-in; do
  echo "--- interpreter and $other"
  diff "$KEEP/interp.txt" "$KEEP/$other.txt" | grep "^[<>]" | grep -v "came to its end\|> ends" | head -12
done
echo "kept in $KEEP"
