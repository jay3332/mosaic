import re,sys,glob,difflib
R=re.compile(r'^(\w+) (".*?(?<!\\)")( = ".*?(?<!\\)")? (.*?) ?at (-?[\d.]+) (-?[\d.]+), ([\d.]+) by ([\d.]+)$')
def rd(f):
    out=[]
    for l in open(f):
        m=R.match(l.strip())
        if not m: print('??',l.strip()); continue
        out.append((m[1],m[2],m[3] or '',m[4].strip(),*[float(m[i]) for i in range(5,9)]))
    return out
def at(a,b):
    t=a[0] in('text','heading')
    if all(abs(a[4+i]-b[4+i])<=(12 if i==2 and t else 6) for i in range(4)): return True
    if a[0]!='text': return False
    s=a[4]-b[4]; e=b[4]+b[6]-a[4]-a[6]
    return min(abs(s),abs(e))<=12 or (a[4]>=b[4]-3 and a[5]>=b[5]-3 and a[4]+a[6]<=b[4]+b[6]+3 and a[5]+a[7]<=b[5]+b[7]+3)
size=sys.argv[1]; most=int(sys.argv[2]); only=sys.argv[3] if len(sys.argv)>3 else ''
import os
for f in sorted(glob.glob(f'{os.environ["CARGO_TARGET_DIR"]}/tmp/app_dev/*/*/{size}_*.found')):
    if only not in f: continue
    a,b=rd(f),rd(f[:-5]+'wanted'); print('==',f.split('/')[-2],f.split('_')[-1][:-6])
    n=0
    def say(s):
        global n
        n+=1
        if n<=most: print('  '+s[:260])
    sm=difflib.SequenceMatcher(None,[x[:2] for x in a],[x[:2] for x in b],autojunk=False)
    fmt=lambda x:f'{x[0]} {x[1]}{x[2]} [{x[3]}] {x[4]:g} {x[5]:g}, {x[6]:g} x {x[7]:g}'
    for op,i1,i2,j1,j2 in sm.get_opcodes():
        if op=='equal':
            for x,y in zip(a[i1:i2],b[j1:j2]):
                if x[2:4]!=y[2:4] or not at(x,y): say(f'~ {fmt(x)}  ->  {y[2]} [{y[3]}] {y[4]:g} {y[5]:g}, {y[6]:g} x {y[7]:g}')
        else:
            for x in a[i1:i2]: say('< '+fmt(x))
            for y in b[j1:j2]: say('> '+fmt(y))
    if n>most: print(f'  and {n-most} more')
