# from the programs of places.py: the same about heights (h), about both sides (b), and with a width that comes from a value (s)
import glob,os,re
for f in glob.glob('w/*.mos'):
    n=os.path.basename(f); s=open(f).read()
    # heights
    i=s.index('component Owner'); a,b=s[:i],s[i:]
    h=b.replace('self.width < 500px','self.height < 300px')
    h=h.replace('Column(width: .fill, align: .start) {','Column(width: .fill, height: .fill, align: .start) {',1).replace('Fills {','Fills(height: .fill) {',1).replace('SidebarLayout(','SidebarLayout(',1).replace('Box(width: .fill, height: 600px)','Box(width: .fill, height: .fill)')
    h=h.replace('component App { Column(width: .fill) { Box(width: 50%)','component App { Column(width: .fill, height: .fill) { Box(width: 50%, height: 50%)')
    h=re.sub(r'for width in \[[^\]]*\]','for width in [800px, 580px, 610px, 500px, 900px, 420px, 1200px]',h)
    h=h.replace('view.resize(width: width, height: 700px)','view.resize(width: 1000px, height: width)')
    os.makedirs('h',exist_ok=True); open('h/'+n,'w').write(a+h)
    # both
    if n.endswith('_only.mos'):
        b2=h.replace('self.height < 300px','self.height < 300px && self.width < 500px').replace('for width in [800px,','for wide in [900px, 1100px, 700px] { for width in [800px,').replace('width: 1000px, height: width','width: wide, height: width').replace('"$width $id:','"$wide $width $id:').replace('flip $width','flip $wide $width')
        b2=re.sub(r'(print\([^\n]*\) \}\n  \})',r'\1 }',b2)
        os.makedirs('b',exist_ok=True); open('b/'+n,'w').write(a+b2)
    # the size comes from the program, beside something that goes
    else:
        c=b
        m=re.search(r'component App \{ Column\(width: \.fill\) \{ Box\(width: 50%\) \{ (.*) \} \} \}\n',c); own=m.group(1)
        c=c.replace(m.group(0),'''component App {
  state size = 600px
  state is_open = false
  Column(width: .fill) {
    Row(width: .fill, align: .start) {
      Box(width: size) { %s }
    }
    Button("s300", on click => size = 300px)
    Button("s700", on click => size = 700px)
    Button("s499", on click => size = 499px)
    Button("s500", on click => size = 500px)
  }
}
'''%own)
        c=re.sub(r'for width in \[[^\]]*\]','for width in [300px, 700px, 499px, 500px, 300px, 499px, 700px]',c).replace('view.resize(width: width, height: 700px)','view.find(.button, "s${(width / 1px).round()}").click()')
        os.makedirs('s',exist_ok=True); open('s/'+n,'w').write(a+c)
