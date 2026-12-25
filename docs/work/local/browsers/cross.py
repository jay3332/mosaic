# cross.py <folder of one engine> <folder of another> <px sideways> <px down> [most]: what `shows_the_same` has written in two engines (`target/tmp/app_dev/shows_the_same`, copied), compared with each other
import re,sys,glob,os,difflib
A,B,sx,sy=sys.argv[1],sys.argv[2],float(sys.argv[3]),float(sys.argv[4]); most=int(sys.argv[5]) if len(sys.argv)>5 else 6
R=re.compile(r'^(\w+) (".*?(?<!\\)")( = ".*?(?<!\\)")? (.*?) ?at (-?[\d.]+) (-?[\d.]+), ([\d.]+) by ([\d.]+)$')
def rd(f):
    out=[]
    for l in open(f):
        m=R.match(l.strip())
        if m: out.append((m[1],m[2],m[3] or '',m[4].strip(),*[float(m[i]) for i in range(5,9)]))
    return out
fmt=lambda x:f'{x[0]} {x[1][:60]}{x[2][:30]} [{x[3]}] {x[4]:g} {x[5]:g}, {x[6]:g} x {x[7]:g}'
same=0
for f in sorted(glob.glob(A+'/**/*.found',recursive=True)):
    g=B+f[len(A):]; name=f[len(A)+1:-6]
    if not os.path.exists(g): print('==',name,'missing'); continue
    a,b=rd(f),rd(g); out=[]
    sm=difflib.SequenceMatcher(None,[x[:2] for x in a],[x[:2] for x in b],autojunk=False)
    for op,i1,i2,j1,j2 in sm.get_opcodes():
        if op=='equal':
            for x,y in zip(a[i1:i2],b[j1:j2]):
                if x[2:4]!=y[2:4] or any(abs(x[4+i]-y[4+i])>(sy if i%2 else sx) for i in range(4)): out.append(f'~ {fmt(x)}  ->  {y[2][:30]} [{y[3]}] {y[4]:g} {y[5]:g}, {y[6]:g} x {y[7]:g}')
        else: out+=['< '+fmt(x) for x in a[i1:i2]]+['> '+fmt(y) for y in b[j1:j2]]
    if not out: same+=1; continue
    print('==',name,len(out)); [print('  '+o[:300]) for o in out[:most]]
print(same,'the same')
