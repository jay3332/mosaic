#!/bin/bash
# whole.sh <worktree> <name>: runs all tests of the committed state of a worktree on GitHub, on the branch local/<name>-whole, which nobody joins.
S=${WORK:?a folder for logs, outside of the repository}; cd $1 || exit 1; N=$2
export GIT_INDEX_FILE=$S/idx-whole-$N; rm -f $GIT_INDEX_FILE; git read-tree HEAD
git show HEAD:.github/workflows/whole.yml | sed -E "s|^    branches: \[.*local/join.*\]|    branches: [local/$N-whole]|" > $S/whole-$N.yml; grep -q "local/$N-whole" $S/whole-$N.yml || { echo "whole.yml is another one now"; exit 1; }
[ -n "$WHOLE_JOBS" ] && python3 - "$S/whole-$N.yml" "$WHOLE_JOBS" <<'PY'
import re,sys
p,jobs=sys.argv[1:]; jobs=jobs.split(','); s=open(p).read()
names=re.findall(r'- \{ name: ([^,]+),',s); bad=[j for j in jobs if j not in names]
if bad: sys.exit(f'no such job: {bad}, there are {names}')
s=''.join(l for l in s.splitlines(True) if not (m:=re.match(r'\s+- \{ name: ([^,]+),',l)) or m.group(1) in jobs)
open(p,'w').write(s)
PY
git update-index --cacheinfo 100644,$(git hash-object -w $S/whole-$N.yml),.github/workflows/whole.yml
for f in $(git ls-files .github/workflows | grep -v whole.yml); do git rm -q --cached $f; done
t=$(git write-tree); unset GIT_INDEX_FILE
old=$(git ls-remote origin refs/heads/local/$N-whole | cut -f1); [ -n "$old" ] && { git cat-file -e $old 2>/dev/null || git fetch -q origin $old; p="-p $old"; }
c=$(git commit-tree $t $p -p HEAD -m "Run all tests once for this state, on a branch that nobody joins")
git push -q origin $c:refs/heads/local/$N-whole 2>&1 | grep -v "^remote" ; echo "$N-whole at ${c:0:8} for $(git log -1 --format='%h %s')"
