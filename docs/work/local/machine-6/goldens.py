import re,sys,difflib
# goldens.py <log> [-v]: cases of `golden` that differ, and how
t=open(sys.argv[1],errors='replace').read()
t=re.sub(r"\x1b\[[0-9;]*m","",t); t=re.sub(r"(?m)^\d{4}-\d\d-\d\dT[\d:.]+Z ","",t)
m=re.search(r"---- golden stdout ----(.*?)(?=\n---- |\nfailures:)",t,re.S)
if not m: print("no golden"); sys.exit()
for c in re.split(r"(?m)^== ",m[1])[1:]:
    name,_,rest=c.partition("\n")
    src,_,rest=rest.partition("\nexpected:"); exp,_,got=rest.partition("\nfound:")
    e=[l for l in exp.strip().split("\n") if l]; g=[l for l in got.strip().split("\n") if l and not l.startswith('note: run with')]
    print("==",name)
    if '-v' in sys.argv: print(src)
    for l in difflib.unified_diff(e,g,lineterm='',n=0):
        if not l.startswith(('---','+++','@@')): print("  ",l[:230])
