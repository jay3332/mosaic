# pages.sh <mosaic> <worktree> <name>
S=$(mktemp -d)
cd $2/examples
for e in hello.mos counter.mos todo.mos settings.mos dashboard.mos apps/notes apps/calendar apps/chat ports/conduit; do
  o=$S/$(echo $e | tr '/.' '__'); $1 build -t web --offline -o $o $e > $o.log 2>&1 || { echo "$e failed: $(tail -2 $o.log | head -1)"; continue; }
  all=$(find $o -type f \( -name '*.js' -o -name '*.css' -o -name '*.html' \) -print0 | sort -z | xargs -0 cat | gzip -9 | wc -c)
  raw=$(find $o -type f \( -name '*.js' -o -name '*.css' -o -name '*.html' \) -print0 | sort -z | xargs -0 cat | wc -c)
  echo "$e $raw $all"
done
