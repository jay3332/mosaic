import re,difflib,sys
t=open(sys.argv[1]).read()
i=t.index('panicked at crates/mosaic_check/tests/golden'); t=t[i:t.index('note: run with',i)]
for part in re.split(r'\n(?=== )',t)[1:]:
    name=part.split('\n')[0].strip()
    if '\nexpected:\n' not in part: print('##### FIX',part[:900]); continue
    a,b=part.split('\nexpected:\n',1); b='\n'+b; e,f=b.split('\nfound:\n',1)
    print('#####',name); print('\n'.join(l[:330] for l in difflib.unified_diff(e.strip('\n').split('\n'),f.strip('\n').split('\n'),lineterm='',n=0)))
