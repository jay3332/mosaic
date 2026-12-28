import sys,re
# conf.py <file>...: the conflicts with three lines around each
for p in sys.argv[1:]:
    L=open(p).read().split("\n"); i=0
    print("########",p)
    while i<len(L):
        if L[i].startswith("<<<<<<<"):
            j=i
            while not L[j].startswith(">>>>>>>"): j+=1
            for k in range(max(0,i-3),min(len(L),j+4)): print(f"{k+1}: {L[k][:210]}")
            print("   ----"); i=j
        i+=1
