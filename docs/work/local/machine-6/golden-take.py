"""golden-take.py <log> <folder of cases> <"file, case">...: takes over what a run on GitHub found for these cases."""
import re,sys
log=open(sys.argv[1]).read(); folder=sys.argv[2]
for want in sys.argv[3:]:
    file,case=want.split(', ',1)
    m=re.search(r'^== '+re.escape(want)+r'\n(.*?)^expected:\n(.*?)^found:\n(.*?)(?=^\n(?:== |failures|note: )|^\n\Z)',log,re.S|re.M)
    if not m: print('not found',want); continue
    code,old,new=m.groups()
    p=f'{folder}/{file}.txt'; s=open(p).read()
    i=s.index(f'## {case}\n'); j=s.find('\n## ',i); j=len(s) if j<0 else j
    part=s[i:j]; head=''.join(l for l in part.splitlines(True) if not l.startswith('>>')).rstrip('\n')+'\n'
    new=''.join(l for l in new.splitlines(True) if l.startswith('>>'))
    s=s[:i]+head+new+s[j:]; open(p,'w').write(s); print('taken',want,len(new.splitlines()))
