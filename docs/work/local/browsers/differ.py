import json,sys,glob,os
out,eng=sys.argv[1:3]; tol=float(sys.argv[3]) if len(sys.argv)>3 else 1.5; most=int(sys.argv[4]) if len(sys.argv)>4 else 6
for f in sorted(glob.glob(f'{out}/*.chromium.json')):
    name=os.path.basename(f)[:-14]; g=f'{out}/{name}.{eng}.json'
    if not os.path.exists(g): print('==',name,'missing'); continue
    a,b=json.load(open(f)),json.load(open(g))
    if 'error' in a or 'error' in b: print('==',name,'ERROR',a.get('error'),b.get('error')); continue
    pa=[p for p in a['problems']]; pb=[p for p in b['problems']]
    x,y=a['all'],b['all']; bad=[]
    if len(x)!=len(y): bad.append(f'  {len(x)} elements against {len(y)}')
    n=0
    x=[p for p in x if '>svg.' not in p[0] and '>path.' not in p[0]]; y=[p for p in y if '>svg.' not in p[0] and '>path.' not in p[0]]
    for i,(p,q) in enumerate(zip(x,y)):
        if p[0]!=q[0]: bad.append(f'  at {i}: {p[0]} against {q[0]}'); break
        is_text=p[0].endswith('#text')
        d=[abs(u-v) for u,v in zip(p[2:6],q[2:6])]
        lim=[tol+ (1.5 if is_text else 0), tol+(4.5 if is_text else 0), max(tol, .03*max(p[4],1)) if is_text else tol, tol+(6 if is_text else 0)]
        if any(u>v for u,v in zip(d,lim)) or p[1]!=q[1] or (not is_text and p[6]<q[6]):
            n+=1
            if n<=most: bad.append(f'  {p[0]} {p[1]!r} {p[2:]} -> {q[1] if q[1]!=p[1] else ""} {q[2:]}')
    if n>most: bad.append(f'  and {n-most} more')
    if pb and pb!=pa: bad.append('  problems: '+' | '.join(s[:200].replace('\n',' ') for s in pb[:3]))
    print('==',name,'same' if not bad else ''); print('\n'.join(bad)) if bad else None
