# a rule, code and a call about `self.width` beside each other, in all places that a view can come from
import os,sys
out=os.path.join(os.getcwd(),'w'); os.makedirs(out,exist_ok=True)
COMMON='''
component Leaf { Box(width: 33px, height: 7px) }
component Sized { Box(width: .fill, height: 9px) { Box(width: if self.width < 90px { 5px } else { 6px }, height: 2px) } }
component Wraps { Sized() }
component Half {
  property children: View
  Column(width: 300px, align: .start) { Box(width: 1px, height: if self.width < 400px { 3px } else { 4px })  children }
}
component Wide {
  property children: View
  Column(width: 800px, align: .start) { Box(width: 1px, height: 3px, when self.width < 400px { set height = 4px })  children }
}
component Low {
  property children: View
  Column(width: 200px, height: 90px, align: .start) { Box(width: 1px, height: if self.height < 100px { 3px } else { 4px })  children }
}
component Plain {
  property children: View
  Column(align: .start) { children }
}
component Slots {
  property header: View
  property footer: View? = none
  property children: View
  Column(width: 700px, align: .start) {
    Box(width: 1px, height: 3px, when self.width < 400px { set height = 4px })
    header
    Half { children }
    if let shown = footer { Low { shown } }
  }
}
component Rows {
  property row: (int) -> View
  Column(width: 250px, align: .start) { for n in 0..<2 { row(n) }  Box(width: 1px, height: if self.width < 400px { 3px } else { 4px }) }
}
component Around {
  property wrap: (View) -> View
  property inner: View
  Column(align: .start) { wrap(inner) }
}
component Items {
  property items: List<View>
  Column(width: 250px, align: .start) { for at in items.indices { items[at] }  Box(width: 1px, height: if self.width < 400px { 3px } else { 4px }) }
}
struct Pair { first: View, second: View? = none }
component Pairs {
  property pair: Pair
  Half { pair.first  if let second = pair.second { second } }
}
'''
IDS=[]
def G(s="", only=False, h=False):
    a='''Box(id: "r%s", width: 100px, height: 10px, when self.width < 500px { set width = 60px })
      '''%s
    k='''Leaf(id: "k%s", when self.width < 500px { set width = 60px })
      Sized(id: "s%s", width: 100px, when self.width < 500px { set width = 60px })
      Wraps(id: "w%s", width: 100px, when self.width < 500px { set width = 60px })
      '''%(s,s,s)
    c='''Box(id: "c%s", width: if self.width < 500px { 60px } else { 100px }, height: 10px)'''%s
    return a+k+('' if only else c)
P={}
def p(name, body, ids=("",), more="", app=None, root="Column(width: .fill, align: .start)", members="", acts=()):
    P[name]=(body,ids,more,app,root,members,acts)
p("children", lambda g: "Half { %s }"%g(""))
p("children_wide", lambda g: "Wide { %s }"%g(""))
p("low", lambda g: "Low { %s }"%g(""))
p("deep", lambda g: "Plain { Wide { Plain { Half { %s } %s } } } %s"%(g("1"),g("2"),g("3")), ("1","2","3"))
p("slots", lambda g: "Slots(header: Column { %s }, footer: Column { %s }) { %s }"%(g("1"),g("2"),g("3")), ("1","2","3"))
p("rows", lambda g: "Rows(row: n => Column { %s })"%g("$n"), ("0","1"))
p("for_inside", lambda g: "Half { for n in 0..<2 { %s } }"%g("$n"), ("0","1"))
p("for_outside", lambda g: "for n in 0..<2 { Half { %s } }"%g("$n"), ("0","1"))
p("branches", lambda g: "Half { if on { %s } else { Wide { %s } } }  Button(\"flip\", on click => on = !on)"%(g("1"),g("1")), ("1",), members="state on = true", acts=("flip",))
p("moves", lambda g: "if on { Half { %s } } else { Plain { %s } }  Button(\"flip\", on click => on = !on)"%(g("1"),g("1")), ("1",), members="state on = true", acts=("flip",))
p("matches", lambda g: "match n % 3 { case 0 { Half { "+g("1")+" } }  case 1 { Wide { Half { "+g("1")+" } } }  case _ { "+g("1")+" } }  Button(\"flip\", on click => n += 1)", ("1",), members="state n = 0", acts=("flip","flip"))
p("part", lambda g: "Half { part(1) }  part(2)", ("1","2"), members=lambda g:"func part(n: int) -> View = Column { %s }"%g("$n"))
p("named", lambda g: "let it: View = Column { %s }  Half { it }"%g(""))
p("listed", lambda g: "Items(items: [Column { %s }, Column { %s }])"%(g("1"),g("2")), ("1","2"))
p("struct", lambda g: "Pairs(pair: Pair(first: Column { %s }, second: Column { %s }))"%(g("1"),g("2")), ("1","2"))
p("layer", lambda g: "Layer { %s }  Half { Layer(anchor: .below) { %s } }"%(g("1"),g("2")), ("1","2"))
p("dialog", lambda g: "Dialog(title: \"Title\", on close => print(\"no\")) { %s }"%g("1"), ("1",))
p("sheet", lambda g: "Sheet(title: \"Title\", on close => print(\"no\")) { Half { %s } }"%g("1"), ("1",))
p("popover", lambda g: "Half { Popover(on close => print(\"no\")) { %s } }"%g("1"), ("1",))
p("own_kind", lambda g: "if is_outer { Box(width: 300px) { Owner(is_outer: false) { %s } } } else { children }"%g("1"), ("1",), members="property is_outer: bool = true\n  property children: View")
p("own_kind_wide", lambda g: "if is_outer { Box(width: 900px) { Owner(is_outer: false) { %s } } } else { children }"%g("1"), ("1",), members="property is_outer: bool = true\n  property children: View")
p("own_through", lambda g: "if is_outer { Between { %s } } else { children }"%g("1"), ("1",), members="property is_outer: bool = true\n  property children: View", more="component Between {\n  property children: View\n  Box(width: 200px) { Owner(is_outer: false) { children } }\n}")
p("wrapped", lambda g: "Around(wrap: wrap, inner: Column { %s })"%g("1"), ("1",), members="property wrap: (View) -> View", app="Owner(wrap: v => Box(width: 200px) { Owner(wrap: w => w) })")
p("wrapped_own", lambda g: "wrap(Column { %s })  shown"%g("$depth"), ("0",), members="property depth: int = 0\n  property wrap: (View) -> View\n  property shown: View", app="Owner(wrap: v => Box(width: 200px) { Owner(depth: 1, wrap: w => Text(\"x\")) { v } })".replace(") { v }",", shown: v)"))
p("root_given", lambda g: "%s"%g("1"), ("1",), root="Fills")
p("scroll", lambda g: "Half { Scroll(height: 100px) { Column(lazy: true) { for n in 0..<2 { Column { %s } } } } }"%g("$n"), ("0","1"))
p("grid", lambda g: "Half { Grid(columns: 2) { %s } Flow { %s } }"%(g("1"),g("2")), ("1","2"))
p("sidebar", lambda g: "SidebarLayout(title: \"T\", navigation: Column { %s }) { Page(title: \"P\") { %s } }"%(g("1"),g("2")), ("2",), root="Box(width: .fill, height: 600px)")
p("custom", lambda g: "Halves { Column(align: .start) { %s } }"%g("1"), ("1",), more="layout Halves() {\n  func arrange(children: Children, limits: Limits) -> Size {\n    var y = 0px\n    for child in children { child.place(x: 0px, y: y, width: 200px)  y += child.height }\n    return Size(if limits.width < 400px { 200px } else { 300px }, y)\n  }\n}")
WIDTHS=[1200,980,1010,900,640,1100,400,1300]
def write(name,body,only):
    b,ids,more,app,root,members,acts=body
    g=lambda s:G(s,only)
    if callable(members): members=members(g)
    more+='''
component Fills {
  property children: View
  Column(width: .fill, align: .start) { Box(width: 1px, height: if self.width < 700px { 3px } else { 4px })  children }
}
'''
    kinds="rksw" if only else "rkswc"
    src=COMMON+more+'''
component Owner {
  %s
  %s {
    %s
  }
}
component App { Column(width: .fill) { Box(width: 50%%) { %s } } }

func line(view: TestView<App.Event>, id: string) -> string =
  %s

test "%s" {
  let view = render App()
  for width in [%s] {
    view.resize(width: width, height: 700px)
    for id in [%s] { print("$width $id: ${line(view, id)}") }
  }
'''%(members,root,b(g),app or "Owner()", "\"".join(["",]+["%s"%" ".join("%s${view.by_id(\"%s$id\").bounds.width / 1px}"%(k,k) for k in kinds)]+[""]), name, ", ".join("%dpx"%w for w in WIDTHS), ", ".join('"%s"'%i for i in ids))
    for a in acts:
        src+='''  view.find(.button, "%s").click()
  for width in [%s] {
    view.resize(width: width, height: 700px)
    for id in [%s] { print("%s $width $id: ${line(view, id)}") }
  }
'''%(a, ", ".join("%dpx"%w for w in WIDTHS[:4]+WIDTHS[-2:]), ", ".join('"%s"'%i for i in ids), a)
    src+="}\n"
    import re
    src=re.sub(r'(?<=\S)  (?=\S)','\n    ',src)
    f=os.path.join(out,name+("_only" if only else "")+".mos"); open(f,'w').write(src); return f
for n,b in P.items():
    write(n,b,False); write(n,b,True)
print(len(P)*2)
