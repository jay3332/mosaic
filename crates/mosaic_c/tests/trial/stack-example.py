# The same as stack.py for the example `build` of mosaic_c in its debug build, which prints the C: stack-example.py EXAMPLE FOLDER LEVEL...
import os, subprocess, sys

example, folder, levels = sys.argv[1], sys.argv[2], sys.argv[3:]
here = os.path.dirname(os.path.abspath(__file__))
FROM = 512 << 20

def works(path, level, size):
    env = dict(os.environ, LD_PRELOAD=os.path.join(here, 'tight.so'), TIGHT_FROM=str(FROM), TIGHT_TO=str(size))
    done = subprocess.run(['bash', '-c', 'ulimit -s unlimited; exec "$@"', '-', example, path, '--optimize', level, '--front', 'hidden'], stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, timeout=600)
    return done.returncode == 0 and len(done.stdout) > 1000, done.stderr[-300:]

def least(path, level):
    fine, said = works(path, level, FROM)
    if not fine: return None, said
    high, low = FROM, 64 << 10
    for size in (1 << 20, 4 << 20, 16 << 20, 64 << 20):
        if works(path, level, size)[0]:
            high = size
            break
        low = size
    while high > low * 1.15:
        middle = int((high * low) ** 0.5) // 4096 * 4096
        if works(path, level, middle)[0]: high = middle
        else: low = middle
    return high, ''

for name in sorted(n[:-4] for n in os.listdir(folder) if n.endswith('.mos')):
    parts = []
    for level in levels:
        try:
            size, why = least(os.path.join(folder, name + '.mos'), level)
            parts.append(f'{level} {size >> 10} KB' if size else f'{level} never: {why}')
        except subprocess.TimeoutExpired:
            parts.append(f'{level} took too long')
    print(f'STACK {name}: ' + ', '.join(parts), file=sys.stderr, flush=True)
