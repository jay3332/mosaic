#!/bin/bash
# try-new.sh <run> [lines]: what fails in a run of `Try` and in none of the full runs of the shared branch
S=${WORK:?a folder for logs, outside of the repository}; R=repos/jay3332/mosaic/actions; mkdir -p $S/ci/$1
for j in $(gh api "$R/runs/$1/jobs?per_page=60" -q '.jobs[]|select(.conclusion=="failure")|.id'); do gh api $R/jobs/$j/logs 2>/dev/null; done | sed -E 's/\x1b\[[0-9;]*m//g' > $S/ci/$1/all.log
[ $(wc -l < $S/ci/$1/all.log) -gt 100 ] || { echo "no log yet: the run isn't over, was green, or GitHub hasn't stored it"; gh api "$R/runs/$1/jobs" -q '.jobs[]|"\(.name): \(.status) \(.conclusion)"'; exit 1; }
grep -E '(error: could not compile|^[^ ]* error(\[E[0-9]+\])?:)' $S/ci/$1/all.log | cut -c1-240 | sed 's/^[^ ]* /!! /' | head -20
python3 "$(dirname "$0")/try-diff.py" $S/ci/$1/all.log ${2:-26} $(ls $S/ci/*/*.failed) | cut -c1-260
