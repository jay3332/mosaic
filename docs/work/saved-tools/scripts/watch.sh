# Tells each failed job and each end of the runs $*
seen=""; left="$*"
while [ -n "$left" ]; do
  next=""
  for r in $left; do
    out=$(~/mosaic-work/bin/first/gh run view $r -R jay3332/mosaic --json status,conclusion,jobs --jq '(.jobs[]|select(.status=="completed" and .conclusion!="skipped" and .conclusion!="success")|"job \(.conclusion) \(.databaseId) \(.name)"), "run \(.status) \(.conclusion)"' 2>/dev/null) || { next="$next $r"; continue; }
    while read -r l; do
      case "$l" in "run completed"*) echo "$r $l";; "run "*) next="$next $r";; job*) case "$seen" in *"$r $l;"*) ;; *) seen="$seen$r $l;"; echo "$r $l";; esac;; esac
    done <<< "$out"
  done
  left="$next"; [ -n "$left" ] && sleep 45
done
