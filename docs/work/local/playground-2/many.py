# views with twenty conditions, at random
import os,random,sys
out=os.path.join(os.getcwd(),'m'); os.makedirs(out,exist_ok=True)
def setter(r,kind):
    k=r.randrange(16)
    return [lambda:'set width = %dpx'%r.randrange(10,150),lambda:'set height = %dpx'%r.randrange(10,90),lambda:'set width = .fill',lambda:'set height = .fill',
     lambda:'set width = %d%%'%r.choice([25,50,75]),lambda:'set min_width = %dpx'%r.randrange(10,80),lambda:'set max_width = %dpx'%r.randrange(30,120),
     lambda:'set align_self = %s'%r.choice(['.start','.center','.end','.stretch']),lambda:'set pad = raw %dpx'%r.randrange(1,9),lambda:'set pad_top = raw %dpx'%r.randrange(1,9),
     lambda:'set fill = %s'%r.choice(['1fr','2fr']),lambda:'set offset_x = %dpx'%r.randrange(1,9),lambda:'set min_height = %dpx'%r.randrange(10,60),
     lambda:'set width = .hug',lambda:'set height = 50%',lambda:('set gap = raw %dpx'%r.randrange(1,9)) if kind!='Box' else 'set pad_start = raw 3px'][k]()
def cond(r,widths,depth=0):
    k=r.randrange(10)
    if k<4: return 'has(%d)'%r.randrange(20)
    if k<6: return 'self.width < %dpx'%r.choice(widths)
    if k<7: return 'self.width >= %dpx'%r.choice(widths)
    if depth>1: return 'has(%d)'%r.randrange(20)
    if k==7: return '!(%s)'%cond(r,widths,depth+1)
    return '(%s) %s (%s)'%(cond(r,widths,depth+1),'&&' if k==8 else '||',cond(r,widths,depth+1))
def view(r,kind,id,n,inside,widths):
    rules=',\n'.join('      when %s { %s }'%(cond(r,widths),'\n set '.join([setter(r,kind)]+([setter(r,kind)[4:]] if r.random()<.25 else []))) for _ in range(n))
    return '%s(\n      id: "%s",\n      width: %s,\n      height: %s,\n%s,\n    ) {\n%s\n    }'%(kind,id,r.choice(['40px','.fill','.hug','50%']),r.choice(['20px','.hug','30px']),rules,inside)
N=int(sys.argv[1]); P=int(sys.argv[2]) if len(sys.argv)>2 else 20
for seed in range(N):
    r=random.Random(seed); widths=[300,450,600,800]
    leaf='Box(id: "leaf", width: %s, height: 10px)'%r.choice(['10px','.fill','30%'])
    inner=view(r,r.choice(['Box','Column','Row']),'inner',P,leaf,widths)
    mid=view(r,r.choice(['Column','Row']),'mid',r.choice([0,2,5]) or 1,inner+'\n    Box(id: "beside", width: 5px, height: 7px)',widths)
    src='''component Many {
  property on: int
  func has(part: int) -> bool = (on >> part) & 1 == 1
  %s(width: .fill, height: 200px, id: "root") {
    %s
  }
}
func at(view: TestView<Many.Event>, id: string) -> string {
  let b = view.by_id(id).bounds
  return "$id ${(b.x / 1px * 10).round()} ${(b.y / 1px * 10).round()} ${(b.width / 1px * 10).round()} ${(b.height / 1px * 10).round()}"
}
test "many %d" {
  var seed = %d
  for _ in 0..<8 {
    seed = (seed * 1103 + 12345) %% 32768
    let on = seed * 32 + seed %% 31
    let view = render Many(on: on)
    for width in [1000px, 700px, 500px, 400px, 250px, 900px] {
      view.resize(width: width, height: 500px)
      print("$on $width ${at(view, "mid")}, ${at(view, "inner")}, ${at(view, "leaf")}, ${at(view, "beside")}")
    }
  }
}
'''%(r.choice(['Column','Row','Box']),mid,seed,seed+7)
    open(os.path.join(out,'m%02d.mos'%seed),'w').write(src)
