"""try-diff.py <log> <lines> <file with known failures>…: what failed in a log of `Try` and in none of the others, each with the start of its output."""
import re, sys
log = [re.sub(r'^\ufeff?[0-9T:.-]*Z ', '', l.rstrip('\n')) for l in open(sys.argv[1], errors='replace')]
most = int(sys.argv[2])
known = set()
for f in sys.argv[3:]:
    for l in open(f, errors='replace'):
        m = re.search(r'test (\S+)', l)
        if m: known.add(m[1])
failed = []
for l in log:
    m = re.match(r'test (\S+)(?: - .*)? \.\.\. .*FAILED', l)
    if m and m[1] != 'result:' and m[1] not in failed: failed.append(m[1])
print(len(failed), 'fail,', len([f for f in failed if f in known]), 'of them elsewhere too')
for t in failed:
    if t in known: continue
    print('=== NEW', t)
    at = [i for i, l in enumerate(log) if l.startswith(f'---- {t} stdout')]
    for i in at[:1]:
        n = 0
        for l in log[i + 1:]:
            if l.startswith('---- ') or n >= most: break
            if l.strip(): print('  ', l[:260]); n += 1
