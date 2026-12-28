"""Gives a name of a file an accent of its own, takes the certain fix, and looks whether the checker finds new mistakes."""
import json, random, re, shutil, subprocess, sys, unicodedata
from pathlib import Path
mosaic, src, work, count, seed = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
R = random.Random(seed)
ACCENT = 'e\u0301'
def check(where):
    out = subprocess.run([mosaic, 'check', '--json', '--limit', 'all', str(where)], capture_output=True, text=True)
    return json.loads(out.stdout)
def errors(report): return report['errors']
shutil.rmtree(work, ignore_errors=True); shutil.copytree(src, work)
files = sorted(work.rglob('*.mos'))
base = errors(check(work))
print('files', len(files), 'errors before', base)
kinds = []; stats = {'certain': 0, 'likely': 0, 'none': 0}
for _ in range(count):
    path = R.choice(files); text = path.read_text()
    words = [w for w in re.findall(r'(?<![\w"#])[a-zA-Z_][a-zA-Z_0-9]{1,}', re.sub(r'//.*', '', text))]
    if not words: continue
    word = R.choice(words)
    # A name in the composed form everywhere is the program that is right; here it is only in this file.
    apart = re.sub(rf'//.*|(?<![\w]){word}(?!\w)', lambda m: m[0] if m[0][:2] == '//' else word + ACCENT, text)
    path.write_text(apart)
    one = json.loads(subprocess.run([mosaic, 'check', '--json', '--limit', 'all', str(path)], capture_output=True, text=True).stdout)
    found = [d for d in one['diagnostics'] if 'composed form' in d.get('message', '')]
    status = ('certain' if found[0]['fixes'][0]['certain'] else 'likely') if found and found[0].get('fixes') else 'none'
    kinds.append((status, word)); stats[status] = stats.get(status, 0) + 1
    if status == 'certain':
        subprocess.run([mosaic, 'fix', str(path)], capture_output=True)
        if '́' in path.read_text(): print('LEFT', path.relative_to(work), word)
        report = check(work)
        if errors(report) != base:
            print('WORSE', path.relative_to(work), word, [ (d['message'][:100]) for d in report['diagnostics'][:3]])
    path.write_text(text)
print(stats); print([w for s, w in kinds if s == 'none'][:20], [w for s, w in kinds if s == 'certain'][:20])
