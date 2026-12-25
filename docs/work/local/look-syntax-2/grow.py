"""Checks programs that grow, with the time and memory of each, to find what doubles with every level.

cargo build -p mosaic_check --example check
python3 docs/work/local/look-syntax-2/grow.py 4,16,40            all kinds
python3 docs/work/local/look-syntax-2/grow.py 17,18,19 struct_const const_list_nest

`CHECK` names the program (target/debug/examples/check otherwise), `MEM` the most memory in GB (3). Only for Linux.
"""
import os
import re
import resource
import subprocess
import sys
import tempfile
import time

S = tempfile.gettempdir()
MEM = int(os.environ.get("MEM", "3"))
BIN = os.environ.get("CHECK", "target/debug/examples/check")
os.makedirs(S + "/nest", exist_ok=True)
def around(a,m,b,pre='',post=''):
    return lambda n: pre+a*n+m+b*n+post
def chain(first,step,last=''):
    return lambda n: first+''.join(step.replace('@N',str(i+1)).replace('@P',str(i)) for i in range(n))+last.replace('@N',str(n))
F={}
C='component P {\n  state n = 1\n  state b = true\n  state s = "x"\n  Column { '
E=' }\n}\n'
F['const_double']=chain('const a0 = 1\n','const a@N = a@P + a@P\n')
F['const_double_wrap']=chain('const a0 = 1.5\n','const a@N = a@P * 0.5 + a@P * 0.5\n')
F['const_string']=chain('const a0 = "ab"\n','const a@N = a@P + a@P\n')
F['const_string_in']=chain('const a0 = "ab"\n','const a@N = "$a@P$a@P"\n')
F['const_list']=chain('const a0 = [1]\n','const a@N = a@P + a@P\n')
F['const_list_nest']=chain('const a0 = [1]\n','const a@N = [a@P, a@P]\n')
F['const_tuple']=chain('const a0 = (1, 2)\n','const a@N = (a@P, a@P)\n')
F['struct_double']=chain('struct S0 { a: int = 1 }\n','struct S@N { a: S@P = S@P()  b: S@P = S@P() }\n','func f() -> S@N = S@N()\n')
F['struct_eq']=chain('struct S0 { a: int = 1 }\n','struct S@N { a: S@P = S@P()  b: S@P = S@P() }\n','func f(x: S@N, y: S@N) -> bool = x == y\nfunc g(x: S@N) -> string = "$x"\n')
F['alias_double']=chain('type A0 = int\n','type A@N = (A@P, A@P)\n','func f(x: A@N) -> A@N = x\n')
F['alias_generic']=chain('type A0<T> = T\n','type A@N<T> = (A@P<T>, A@P<T>)\n','func f(x: A@N<int>) -> A@N<int> = x\n')
F['generic_calls']=chain('func f0<T>(x: T) -> int = 1\n','func f@N<T>(x: T) -> int = f@P((x, x))\n','func g() -> int = f@N(1)\n')
F['generic_two']=chain('func f0<T>(x: T) -> int = 1\n','func f@N<T>(x: T) -> int = f@P([x]) + f@P((x, x))\n','func g() -> int = f@N(1)\n')
F['func_two']=chain('func f0() -> int = 1\n','func f@N() -> int = f@P() + f@P()\n','const a = f@N()\n')
F['func_infer']=chain('func f0(x: int) = x\n','func f@N(x: int) = f@P(x) + f@P(x)\n','const a = f@N(1)\n')
F['comp_two']=chain('component C0 { Text("a") }\n','component C@N { Column { C@P()  C@P() } }\n','component Z { C@N() }\n')
F['comp_children']=chain('component C0 { property children: View\n Column { children } }\n','component C@N { property children: View\n Row { C@P { children }  C@P { children } } }\n','component Z { C@N { Text("a") } }\n')
F['comp_button_children']=chain('component C0 { property children: View\n Button(on click => {}) { children } }\n','component C@N { property children: View\n Row { C@P { children }  C@P { children } } }\n','component Z { C@N { Text("a") } }\n')
F['templates']=chain('template T0 for Button { set opacity = 50% }\n','template T@N for Button { use T@P\n use T@P }\n','component Z { Button("a", use T@N, on click => {}) }\n')
F['templates_when']=chain('template T0 for Button { set opacity = 50% }\n','template T@N for Button { when hovered { use T@P }\n when focused { use T@P } }\n','component Z { Button("a", use T@N, on click => {}) }\n')
F['template_when_nest']=around('when hovered { set opacity = 50%\n ','set radius = 1px',' }','template T for Button { ',' }\ncomponent Z { Button("a", use T, on click => {}) }\n')
F['computed']=lambda n:'component P {\n state c0 = 1\n'+''.join(f' computed c{i+1} = c{i} + c{i}\n' for i in range(n))+f' Text("$c{n}")\n}}\n'
F['state_if']=around('if b { Text("a") } else { ','Text("b")',' }',C,E)
F['if_both']=around('if b { if n > 1 { Text("a") } else { Text("c") } } else { ','Text("b")',' }',C,E)
F['if_value']=around('if b { 1 } else { ','2',' }','func f(b: bool) -> int = ','\n')
F['if_value_num']=around('if b { 1 } else { ','2.5',' }','func f(b: bool) -> float = ','\n')
F['if_cond']=around('if (','b',') { true } else { false }','func f(b: bool) -> bool = ','\n')
F['match_value']=around('match n { case 0 => ','1','  case _ => 2 }','func f(n: int) -> int = ','\n')
F['match_scrut']=around('match (','n',') { case 0 => 1  case _ => 2 }','func f(n: int) -> int = ','\n')
F['some_pat']=lambda n:'func f(x: int'+'?'*1+') -> int = match x { '+'case '+'.some('*1+'1'+')'*1+' => 1 case _ => 2 }\n'
def exh(n):
    t=', '.join(['bool']*n); 
    rows=''.join('  case ('+', '.join('true' if j==i else '_' for j in range(n))+') => %d\n'%i for i in range(n))
    return f'func f(x: ({t})) -> int = match x {{\n{rows}  case _ => 9\n}}\n'
F['exhaust_diag']=exh
def exh2(n):
    t=', '.join(['bool']*n); 
    rows=''.join('  case ('+', '.join('true' if j==i else '_' for j in range(n))+') => %d\n'%i for i in range(n))
    return f'func f(x: ({t})) -> int = match x {{\n{rows}}}\n'
F['exhaust_missing']=exh2
def exh3(n):
    k=max(2,n//2); t=', '.join(['bool']*(2*k))
    rows=''
    for i in range(k):
        for v in ('true','false'):
            rows+='  case ('+', '.join(v if j in(2*i,2*i+1) else '_' for j in range(2*k))+f') => {i}\n'
    return f'func f(x: ({t})) -> int = match x {{\n{rows}}}\n'
F['exhaust_pairs']=exh3
F['exhaust_enum']=lambda n: 'enum E { '+'  '.join(f'case c{i}' for i in range(n))+' }\nfunc f(a: E, b: E, c: E) -> int = match (a, b, c) {\n'+''.join(f'  case (.c{i}, .c{(i*7+1)%n}, _) => 1\n  case (_, .c{i}, .c{(i*3+2)%n}) => 2\n' for i in range(n))+'}\n'
F['or_pat']=lambda n:'func f(x: ('+', '.join(['int']*n)+')) -> int = match x { case ('+', '.join(['1 | 2']*n)+') => 1  case _ => 2 }\n'
F['lambda_infer']=around('g(x => ','1',')','func g(f: (int) -> int) -> int = f(1)\nfunc f() -> int = ','\n')
F['lambda_generic']=around('g(x => ','1',')','func g<T>(f: (int) -> T) -> T = f(1)\nfunc f() -> int = ','\n')
F['lambda_generic2']=around('g(1, x => ','x',')','func g<T, U>(a: T, f: (T) -> U) -> U = f(a)\nfunc f(x: int) -> int = ','\n')
F['map_nest']=around('[1, 2].map(x => ','x',').count','func f(x: int) -> int = ','\n')
F['map_nest_list']=around('[1].map(x => ','x',')','func f(x: int) {\n let a = ','\n}\n')
F['map_chain']=around('','[1]','.map(x => x + 1)','func f() -> List<int> = ','\n')
F['filter_sorted']=around('','[1]','.filter(x => x > 1).map(x => x * 2)','func f() -> List<int> = ','\n')
F['list_nest']=around('[','1',']','const a = ','\n')
F['list_nest_mixed']=around('[[], ','[1]',']','const a = ','\n')
F['list_num']=lambda n:'const a = ['+', '.join(['1','2.5']*n)+']\n'
F['map_lit']=around('["a": ','1',']','const a = ','\n')
F['tuple_nest']=around('(1, ','1',')','const a = ','\n')
F['call_nest']=around('g(','1',')','func g(a: int, b: int = 2) -> int = a\nconst a = ','\n')
F['call_nest_gen']=around('g(','1',')','func g<T>(a: T) -> T = a\nconst a = ','\n')
F['call_opt']=around('g(','1',')','func g<T>(a: T?) -> T? = a\nfunc f() { let a = ','\n}\n')
F['ops_mixed']=lambda n:'func f(a: int, b: float) -> float = b'+' + 1 * b - 2 / b'*n+'\n'
F['ops_err']=lambda n:'func f(a: int, b: string) -> float = b'+' + a * b - "a"'*n+'\n'
F['units']=lambda n:'component Z { Text("a", width: 1px'+' + 50% - 2px'*n+') }\n'
F['coalesce']=lambda n:'func f(a: int?) -> int = '+'a ?? '*n+'1\n'
F['optional_chain']=lambda n:'struct S { s: S?\n }\nfunc f(a: S) { let b = a'+'.s?'*n+'\n}\n'
F['strings']=around('"${','n','}"','func f(n: int) -> string = ','\n')
F['strings_two']=around('"$n ${"b" + ','"c"','}"','func f(n: int) -> string = ','\n')
F['closure_nest']=around('() => ','1','','func f() { let a = ','\n}\n')
F['func_type']=around('(int) -> ','int','','func f(a: ',') {}\n')
F['func_type_arg']=around('(','int',') -> int','func f(a: ',') {}\n')
F['type_list']=around('List<','int','>','func f(a: ',') {}\n')
F['type_map']=around('Map<string, ','int','>','func f(a: ',') -> bool = a == a\n')
F['type_opt']=around('','int','?','func f(a: ',') {}\n')
F['if_let']=lambda n:'func f(a: int?) -> int {\n'+'if let x = a {\n'*n+'return x\n'+'}\n'*n+'return 1\n}\n'
F['guards']=lambda n:'func f(a: int?) -> int {\n'+'if a == none { return 1 }\n'*n+'return a\n}\n'
F['narrow']=lambda n:'func f(a: int?, b: bool) -> int {\n var x = a\n'+'if b { x = none } else { x = 1 }\n'*n+'return x ?? 1\n}\n'
F['loops']=around('for i in [1] {\n','x += 1\n','}\n','func f() {\n var x = 0\n','}\n')
F['while']=around('while x < 9 {\n','x += 1\n','}\n','func f() {\n var x = 0\n','}\n')
F['while_two']=around('while x < 9 { while x < 8 { x += 1 }\n','x += 1\n','}\n','func f() {\n var x = 0\n','}\n')
F['async']=lambda n:'async func f0() -> int = 1\n'+''.join(f'async func f{i+1}() -> int {{\n let a = await f{i}()\n let b = await f{i}()\n return a + b\n}}\n' for i in range(n))
F['rec_struct']=lambda n:''.join(f'struct R{i} {{ a: List<R{(i+1)%n}>  b: List<R{(i+2)%n}> }}\n' for i in range(n))+'func f(x: R0, y: R0) -> bool = x == y\n'
F['rec_enum']=lambda n:''.join(f'enum R{i} {{ case a(x: List<R{(i+1)%n}>)  case b(y: List<R{(i+2)%n}>)  case z }}\n' for i in range(n))+'func f(x: R0) -> int = match x { case a(_) => 1 case _ => 2 }\n'
F['enum_nest_pat']=lambda n:'enum L { case nil  case cons(a: List<L>) }\nenum T0 { case x  case y }\n'+''.join(f'enum T{i+1} {{ case a(x: T{i}, y: T{i})  case b(x: T{i}) }}\n' for i in range(n))+f'func f(t: T{n}) -> int = match t {{ case a(_, _) => 1 }}\n'
F['view_param']=around('Row(gap: if b { 1px } else { 2px }) { ','Text("a")',' }',C,E)
F['view_with_style']=around('Row(use Card, opacity: if b { 50% } else { 100% }) { when b { set opacity = 10% }  ','Text("a")',' }','template Card for View { set pad = 1px }\n'+C,E)
F['handlers']=around('Button(on click => { if b { n += 1 } }) { ','Text("a $n")',' }',C,E)
F['bind_nest']=around('Row { TextField(value: bind s, label: "a")  ','Text("a")',' }',C,E)
F['for_views']=around('for i in [1, 2] key i { Text("$i")  ','Text("a")',' }',C,E)
F['match_views']=around('match n { case 0 => Text("z")  case _ => Row { ','Text("a")',' } }',C,E)
F['match_views2']=around('match n { case 0 => Row { ','Text("a")',' }  case _ => Text("z") }',C,E)
F['lists']=around('List(items: [1, 2], key: i => "$i", row: i => ','Text("a")',')',C,E)
F['scroll']=around('Scroll { Column { ','Text("a")',' } }',C,E)
F['view_funcs']=chain('func v0() -> View = Text("a")\n','func v@N() -> View = Row(children: if 1 > 2 { v@P() } else { v@P() })\n','component Z { v@N() }\n')
F['view_const']=chain('component C0 { Text("a") }\n','','component Z { let a = 1 \n Text("$a") }\n')
F['props_through']=lambda n:'component C0 { property a: int\n Text("$a") }\n'+''.join(f'component C{i+1} {{ property a: int\n Row {{ C{i}(a: a + 1)  C{i}(a: a * 2) }} }}\n' for i in range(n))+f'component Z {{ C{n}(a: 1) }}\n'
F['text_in_comp']=lambda n:'component C0 { property t: string\n Button(t, on click => {}) }\n'+''.join(f'component C{i+1} {{ property t: string\n Row {{ C{i}(t: t)  C{i}(t: "$t") }} }}\n' for i in range(n))+f'component Z {{ C{n}(t: "") }}\n'
F['views_prop']=lambda n:'component C0 { property a: View\n property b: View\n Row { a\n b } }\n'+''.join(f'component C{i+1} {{ property a: View\n property b: View\n C{i}(a: Row {{ a\n b }}, b: Row {{ b\n a }}) }}\n' for i in range(n))+f'component Z {{ C{n}(a: Text("a"), b: Text("b")) }}\n'
F['button_prop']=lambda n:'component C0 { property a: View\n property b: View\n Button(on click => {}) { a\n b } }\n'+''.join(f'component C{i+1} {{ property a: View\n property b: View\n C{i}(a: Row {{ a\n b }}, b: Row {{ b\n a }}) }}\n' for i in range(n))+f'component Z {{ C{n}(a: Spacer(), b: Spacer()) }}\n'
F['trait']=lambda n:'func f<T: Equatable>(a: T, b: T) -> bool = a == b\nfunc g(a: '+'List<'*n+'int'+'>'*n+') -> bool = f(a, a)\n'
F['anim']=around('Row(opacity: 50%) { if b { Text("q") }  ','Text("a")',' }',C,E)
F['unknown_names']=lambda n:'func f() {\n'+''.join(f' let variable_{i} = variabel_{i} + variabel_{i+1}\n' for i in range(n*8))+'}\n'
F['many_locals']=lambda n:'func f() {\n'+''.join(f' let v{i} = {i}\n' for i in range(n*30))+'}\n'
F['many_consts']=lambda n:''.join(f'const v{i} = {i}\n' for i in range(n*30))
F['many_views']=lambda n:'component Z { Column {\n'+'Text("a")\n'*(n*30)+'} }\n'
F['cycle_infer']=lambda n:''.join(f'func f{i}(x: int) = f{(i+1)%n}(x) + f{(i+2)%n}(x)\n' for i in range(n))
F['cycle_const']=lambda n:''.join(f'const c{i} = c{(i+1)%n} + c{(i+2)%n}\n' for i in range(n))
F['cycle_comp']=lambda n:''.join(f'component C{i} {{ Row {{ C{(i+1)%n}()  C{(i+2)%n}() }} }}\n' for i in range(n))
F['cycle_templ']=lambda n:''.join(f'template C{i} for View {{ use C{(i+1)%n}\n use C{(i+2)%n} }}\n' for i in range(n))+'component Z { Text("a", use C0) }\n'
F['struct_eq_only']=chain('struct S0 { a: int = 1 }\n','struct S@N { a: S@P = S@P()  b: S@P = S@P() }\n','func f(x: S@N, y: S@N) -> bool = x == y\n')
F['struct_str_only']=chain('struct S0 { a: int = 1 }\n','struct S@N { a: S@P = S@P()  b: S@P = S@P() }\n','func g(x: S@N) -> string = "$x"\n')
F['struct_plain']=chain('struct S0 { a: int }\n','struct S@N { a: S@P  b: S@P }\n','func g(x: S@N) -> S@N = x\n')
F['struct_const']=chain('struct S0 { a: int = 1 }\n','struct S@N { a: S@P = S@P()  b: S@P = S@P() }\n','const x = S@N()\n')
F['struct_state']=chain('struct S0 { a: int = 1 }\n','struct S@N { a: S@P = S@P()  b: S@P = S@P() }\n','component Z { state x = S@N()\n Text("${x == x}") }\n')
G=lambda last: chain('struct S0 { a: int = 1 }\n','struct S@N { a: S@P = S@P()  b: S@P = S@P() }\n',last)
F2=set(F)
F['json']=G('func f(x: S@N) -> string = json.encode(x)\n')
F['map_key']=G('func f(x: S@N) -> Map<S@N, int> = [x: 1]\n')
F['bound']=G('func e<T: Equatable>(a: T) -> bool = a == a\nfunc f(x: S@N) -> bool = e(x)\n')
F['list_contains']=G('func f(x: List<S@N>, y: S@N) -> bool = x.contains(y)\n')
F['spawn']=G('component Z { state x = S@N()\n Button("a", on click => { x.a = x.b }) }\n')
F['prop']=G('component Y { property x: S@N\n Text("a") }\ncomponent Z { state x = S@N()\n Y(x: x) }\n')
F['eq_generic']=lambda n:'struct W<T> { a: T  b: T }\nfunc f(x: '+'W<'*n+'int'+'>'*n+') -> bool = x == x\n'
F['eq_enum']=lambda n:'enum E0 { case a  case b }\n'+''.join(f'enum E{i+1} {{ case a(x: E{i})  case b(x: E{i}, y: List<E{i}>) }}\n' for i in range(n))+f'func f(x: E{n}) -> bool = x == x\n'
F['eq_not']=lambda n:'struct S0 { a: () -> int }\n'+''.join(f'struct S{i+1} {{ a: S{i}  b: S{i} }}\n' for i in range(n))+f'func f(x: S{n}) -> bool = x == x\n'
F['grows']=lambda n:'struct S<T> { a: List<S<List<T>>>  b: List<S<Set<T>>>  c: T }\nfunc f(x: S<int>) -> bool = x == x\n'
F['grows_one']=lambda n:'struct S<T> { a: List<S<List<T>>>  c: T }\nfunc f(x: S<int>) -> bool = x == x\n'
F['grows_enum']=lambda n:'enum S<T> { case a(x: S<List<T>>)  case b(x: S<T?>)  case c(x: T) }\nfunc f(x: S<int>) -> bool = x == x\n'
F['trait_way']=lambda n:'trait Shown { func shown() -> string }\nextend int: Shown { func shown() -> string = "a" }\nstruct W<T> { a: T }\nextend<T: Shown> W<T>: Shown { func shown() -> string = a.shown() }\nfunc f(x: '+'W<'*n+'int'+'>'*n+') -> string = x.shown()\n'
F['trait_two']=lambda n:'trait Shown { func shown() -> string }\nextend int: Shown { func shown() -> string = "a" }\nstruct W<T, U> { a: T  b: U }\nextend<T: Shown, U: Shown> W<T, U>: Shown { func shown() -> string = a.shown() }\n'+'type W0 = int\n'+''.join(f'type W{i+1} = W<W{i}, W{i}>\n' for i in range(n))+f'func f(x: W{n}) -> string = x.shown()\n'
F['struct_generic_two']=lambda n:'struct W<T, U> { a: T  b: U }\n'+'type W0 = int\n'+''.join(f'type W{i+1} = W<W{i}, W{i}>\n' for i in range(n))+f'func f(x: W{n}) -> bool = x == x\n'
F['theme_chain']=lambda n:'theme T0 { look { hue = 10.0 } }\n'+''.join(f'theme T{i+1}: T{i} {{ look {{ hue = {i}.0 }} }}\n' for i in range(n))+f'component Z {{ Row(theme: T{n}) {{ Text("a") }} }}\n'
F['theme_nest']=around('Row(theme: A) { Row(theme: B) { ','Text("a", color: color.accent)',' } }','theme A { look { hue = 10.0 } }\ntheme B { look { hue = 20.0 } }\n'+C,E)
F['theme_many']=lambda n:''.join(f'theme A{i} {{ look {{ hue = {i}.0 }} }}\n' for i in range(n))+'component X0 { Text("a", color: color.accent) }\n'+''.join(f'component X{i+1} {{ Row {{ Row(theme: A{i}) {{ X{i}() }}  Row(theme: A{(i+1)%n}) {{ X{i}() }} }} }}\n' for i in range(n))+f'component Z {{ X{n}() }}\n'
F['width_nest']=lambda n:'component X0 { if self.width > 9px { Text("a") } }\n'+''.join(f'component X{i+1} {{ Column {{ if self.width > {i}px {{ X{i}() }} else {{ X{i}() }} }} }}\n' for i in range(n))+f'component Z {{ X{n}() }}\n'
F['nested_template_args']=lambda n:'template T0(a: px) for View { set pad = a }\n'+''.join(f'template T{i+1}(a: px) for View {{ use T{i}(a: a + 1px)\n use T{i}(a: a * 2) }}\n' for i in range(n))+f'component Z {{ Text("a", use T{n}(a: 1px)) }}\n'
F['computed_two_comps']=lambda n:'component C0 { property a: int\n computed b = a + a\n Text("$b") }\n'+''.join(f'component C{i+1} {{ property a: int\n computed b = a + a\n Row {{ if b > 1 {{ C{i}(a: b) }} else {{ C{i}(a: a) }} }} }}\n' for i in range(n))+f'component Z {{ C{n}(a: 1) }}\n'
F['pat_nested']=lambda n:'enum L { case nil  case cons(a: L?, b: L?) }\nfunc f(x: L) -> int = match x {\n'+''.join('  case '+'.cons('*k+'_'+', _)'*k+f' => {k}\n' for k in range(n,0,-1))+'  case .nil => 0\n}\n'
F['func_args']=lambda n:'func g(a: int, b: int) -> int = a\nfunc f(x: int) -> int = '+'g(g(x, x), '*n+'x'+')'*n+'\n'
F['tern']=lambda n:'func f(x: int) -> int {\n'+'if x > 1 { if x > 2 { return 1 } }\n'*n+'return 2 }\n'
F['must_return']=around('if b { return 1 } else { ','return 2',' }','func f(b: bool) -> int {\n','\n}\n')
F['string_long']=lambda n:'func f(x: int) -> string = "'+'$x ${x + 1} '*(n*20)+'"\n'
F['errors_nest']=around('g(','nope',')','func g(a: int) -> int = a\nfunc f() { let a = ','\n}\n')
F['errors_lambda']=around('h(x => ','nope',')','func f() { let a = ','\n}\n')
F['errors_view']=around('Buton(on click => {}) { ','Txt("a")',' }',C,E)
F['errors_args']=around('Button(foo: 1, on click => {}) { ','Text("a", bar: 2)',' }',C,E)
F['errors_type']=around('g(b: ','"a"',')','func g(a: int, b: int = 1) -> int = a\nfunc f() { let a = ','\n}\n')
F['errors_op']=around('("a" + ','1',')','func f() { let a = ','\n}\n')
F['errors_match']=around('match x { case .a => ','1',' }','func f(x: int) { let a = ','\n}\n')
F['errors_member']=lambda n:'func f(x: int) { let a = x'+'.foo(1)'*n+'\n}\n'
NEW=[x for x in F if x not in F2]
def run(name,n,limit=20):
    p=f'{S}/nest/{name}.mos'; open(p,'w').write(F[name](n))
    def lim(): resource.setrlimit(resource.RLIMIT_AS,(MEM<<30,MEM<<30))
    with open(S+'/nest/out','wb') as o, open(S+'/nest/err','wb') as e:
        q=subprocess.Popen([BIN,p],stdout=o,stderr=e,preexec_fn=lim)
        end=time.time()+limit*3; st=''
        while True:
            pid,code,use=os.wait4(q.pid,os.WNOHANG)
            if pid: break
            cpu=sum(float(x) for x in open(f'/proc/{q.pid}/stat').read().rsplit(')',1)[1].split()[11:13])/100
            if cpu>limit or time.time()>end:
                q.kill(); _,code,use=os.wait4(q.pid,0); st='TIMEOUT'; break
            time.sleep(0.02)
        q.returncode=code
    u,rss=use.ru_utime,use.ru_maxrss//1024
    o=open(S+'/nest/out','rb').read(); e=open(S+'/nest/err','rb').read()
    if q.returncode not in(0,None) and not st: st='EXIT %s %s'%(q.returncode,e.decode('utf8','replace')[:200].replace('\n',' '))
    codes=sorted(set(re.findall(r'(?:error|warning)\[([\w.]+)\]',o.decode('utf8','replace'))))
    return u,rss,st,codes
if __name__=='__main__':
    levels=[int(x) for x in sys.argv[1].split(',')]
    names=sys.argv[2:] or list(F)
    if names==['new']: names=NEW
    for name in names:
        out=[]
        for n in levels:
            u,rss,st,codes=run(name,n); out.append(f'{n}:{u:.2f}s/{rss}M{" "+st if st else ""}')
            if st: break
        print(name,'|',' '.join(out),'|',' '.join(codes)[:120],flush=True)
