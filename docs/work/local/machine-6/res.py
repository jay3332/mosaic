import re,sys
# res.py: resolves conflicts of one file by a list of choices: o(urs), t(heirs), ot, to, or text
def resolve(path, choices):
    s=open(path).read()
    parts=re.split(r"(<<<<<<< [^\n]*\n.*?>>>>>>> [^\n]*\n)",s,flags=re.S)
    n=0; out=[]
    for p in parts:
        if p.startswith("<<<<<<< "):
            m=re.match(r"<<<<<<< [^\n]*\n(.*?)(?:\|\|\|\|\|\|\|[^\n]*\n.*?)?=======\n(.*?)>>>>>>> [^\n]*\n",p,re.S)
            o,t=m.group(1),m.group(2)
            c=choices[n] if isinstance(choices,list) else choices
            n+=1
            out.append({"o":o,"t":t,"ot":o+t,"to":t+o}.get(c,c))
        else: out.append(p)
    if isinstance(choices,list): assert n==len(choices),(path,n)
    open(path,"w").write("".join(out)); print(path,n)
