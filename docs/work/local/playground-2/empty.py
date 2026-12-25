# texts that become empty and come back, in many places
import os
out=os.path.join(os.getcwd(),'t'); os.makedirs(out,exist_ok=True)
VALUES=['""','"a"','" "','"\\n"','"a\\n"','"\\na"','"a\\n\\n"','"\\n\\n"','"a b\\nc"','"\u200b"']
places={
'plain':'Text(s, id: "x")',
'clamped':'Text(s, id: "x", max_lines: 2)',
'ellipsis':'Text(s, id: "x", overflow: .ellipsis)',
'large':'Text(s, id: "x", font: font.body.with(size: 30px, line: 41px))',
'inherited':'Column(font: font.body.with(size: 30px, line: 41px)) { Text(s, id: "x") }',
'joined':'Text("$s$s", id: "x")',
'maybe':'Text(if s == "a" { "" } else { s }, id: "x")',
'ruled':'Text(s, id: "x", when s == "a" { set font = font.body.with(size: 30px, line: 41px) })',
'spans':'Text(id: "x") {\n Span(s)\n Span(s)\n }',
'span_if':'Text(id: "x") {\n if s != "a" { Span(s) }\n }',
'span_for':'Text(id: "x") {\n for n in 0..<s.count { Span("b") }\n }',
'span_large':'Text(id: "x") {\n Span(s, font: font.body.with(size: 30px, line: 41px))\n }',
'span_deep':'Text(id: "x") {\n s\n }',
'gradient':'Text(s, id: "x", color: gradient)',
'component':'Named(s, id: "x")',
'own_text':'Box(id: "x") { s }',
'button':'Button(on click => print("no"), id: "x") { Text(s) }',
'row':'Row(id: "x", align: .baseline) {\n Text(s)\n Text("b", font: font.body.with(size: 30px, line: 41px))\n }',
'flow':'Flow(id: "x", gap: 3px) {\n Text(s)\n Text(s)\n }',
'given':'Given(id: "x") { Text(s) }',
'filled':'Column(width: 200px, height: 100px) { Text(s, id: "x", fill: true) }',
'least':'Text(s, id: "x", min_height: 30px)',
'padded':'Text(s, id: "x", pad: 4px, border_top: Border(color.line, width: 3px))',
'label':'Text("", id: "x")',
}
for n,p in places.items():
    if n=='gradient': p=p.replace('gradient','color.text')
    src='''component Named {
  property s: string
  Text(s)
}
component Given {
  property children: View
  Column { children }
}
component App {
  state s = ""
  Column(align: .start) {
    %s
    Box(id: "after", width: 10px, height: 10px)
%s
  }
}
test "%s" {
  let view = render App()
  print("${view.by_id("x").bounds.height} ${view.by_id("after").bounds.y}")
%s
}
'''%(p,'\n'.join('    Button("v%d", on click => s = %s)'%(i,v) for i,v in enumerate(VALUES)),n,
 '\n'.join('  view.find(.button, "v%d").click()\n  print("%d ${view.by_id("x").bounds.height / 1px} ${view.by_id("after").bounds.y / 1px}")'%(i,i) for i in [1,0,2,3,0,4,5,0,6,7,8,0,9,1,0]))
    open(os.path.join(out,n+'.mos'),'w').write(src)
print(len(places))
