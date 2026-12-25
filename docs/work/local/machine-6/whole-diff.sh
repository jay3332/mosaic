#!/bin/bash
# whole-diff.sh <run of the base> <run>: which tests fail in one and not in the other, job by job
S=${WORK:?a folder for logs, outside of the repository}/ci; mkdir -p $S; R=repos/jay3332/mosaic/actions
fails() { mkdir -p $S/$1; gh api "$R/runs/$1/jobs?per_page=60" --jq '.jobs[]|select(.status=="completed")|"\(.id)\t\(.name)\t\(.conclusion)"' > $S/$1/jobs
  while IFS=$'\t' read -r id name c; do f="$S/$1/${name//\//_}"; [ "$c" = failure ] || { : > "$f.failed"; continue; }
    [ -s "$f.log" ] || gh api "$R/jobs/$id/logs" 2>/dev/null | sed -E 's/^[0-9T:.\-]+Z //; s/\x1b\[[0-9;]*m//g' > "$f.log"
    { grep -oE "^test .* \.\.\. FAILED" "$f.log" | sed 's/ \.\.\. FAILED//'; grep -E "^error(\[E[0-9]+\])?: " "$f.log" | grep -v "test failed, to rerun\|target failed\|targets failed"; grep -E "^(FAIL|✖|not ok)" "$f.log"; } | sort -u > "$f.failed"; done < $S/$1/jobs; }
fails $1; fails $2
while IFS=$'\t' read -r id name c; do n="${name//\//_}"; [ -f "$S/$1/$n.failed" ] || { echo "## $name: not in the base yet ($c)"; continue; }
  new=$(comm -13 "$S/$1/$n.failed" "$S/$2/$n.failed"); gone=$(comm -23 "$S/$1/$n.failed" "$S/$2/$n.failed")
  was=$(awk -F'\t' -v n="$name" '$2==n{print $3}' $S/$1/jobs); [ "$was" != "$c" ] && [ "$c" = failure ] && echo "!! $name: was $was, is $c"
  echo "## $name: $c, $(wc -l < "$S/$2/$n.failed") failing"; [ -n "$new" ] && echo "$new" | sed 's/^/   NEW  /'; [ -n "$gone" ] && echo "$gone" | sed 's/^/   gone /'; done < $S/$2/jobs
