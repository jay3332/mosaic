// Programs that are nested as deeply as the parser allows, in every way that a program can be.

/** What each level adds, around what is in the middle. */
const ways = {
  parentheses: n => `const a: int = ${'('.repeat(n)}1${')'.repeat(n)}\n`,
  negations: n => `const a: bool = ${'!'.repeat(n)}true\n`,
  sums: n => `func f(n: int) -> int = ${'(1 + '.repeat(n)}n${')'.repeat(n)}\n`,
  'long sums': n => `func f(n: int) -> int = n${' + n'.repeat(n)}\n`,
  lists: n => `const a = ${'['.repeat(n)}1${']'.repeat(n)}\n`,
  tuples: n => `const a = ${'('.repeat(n)}1${', 1)'.repeat(n)}\n`,
  choices: n => `func f(b: bool) -> int = ${'if b { 1 } else { '.repeat(n)}2${' }'.repeat(n)}\n`,
  calls: n => `func g(n: int) -> int = n\nfunc f(n: int) -> int = ${'g('.repeat(n)}n${')'.repeat(n)}\n`,
  'generic calls': n => `func g<T>(x: T) -> T = x\nfunc f(n: int) -> int = ${'g('.repeat(n)}n${')'.repeat(n)}\n`,
  methods: n => `func f(n: int) -> int = n${'.abs()'.repeat(n)}\n`,
  lambdas: n => `const a = ${'() => '.repeat(n)}1\n`,
  'lambdas in calls': n => `func f(a: List<int>) -> int {\n  ${'a.map(x => '.repeat(n)}1${')'.repeat(n)}\n  return 1\n}\n`,
  'blocks in lambdas': n => `func f() {\n  let a = ${'() => { let b = '.repeat(n)}1${' }'.repeat(n)}\n}\n`,
  texts: n => `func f(n: int) -> string = ${'"a${'.repeat(n)}n${'}"'.repeat(n)}\n`,
  ifs: n => `func f(b: bool) {\n${'if b { '.repeat(n)}${'}'.repeat(n)}\n}\n`,
  'long ifs': n => `func f(n: int) -> int {\n  if n == 0 { return 0 }${' else if n == 1 { return 1 }'.repeat(n)}\n  return 2\n}\n`,
  loops: n => `func f(a: List<int>) {\n${'for x in a { '.repeat(n)}${'}'.repeat(n)}\n}\n`,
  matches: n => `func f(o: int?) -> int = ${'(match o { case none => 1, case some => '.repeat(n)}2${' })'.repeat(n)}\n`,
  types: n => `func f(a: ${'List<'.repeat(n)}int${'>'.repeat(n)}) {}\n`,
  'types of functions': n => `func f(a: ${'(int) -> '.repeat(n)}int) {}\n`,
  optionals: n => `func f(a: int${'?'.repeat(n)}) {}\n`,
  views: n => `component A {\n${'Column { '.repeat(n)}Text("a")${' }'.repeat(n)}\n}\n`,
  'views in conditions': n => `component A {\n  property b: bool\n${'if b { Column { '.repeat(n)}Text("a")${' } }'.repeat(n)}\n}\n`,
  'views in loops': n => `component A {\n  property a: List<int>\n${'for x in a key x { Row { '.repeat(n)}Text("a")${' } }'.repeat(n)}\n}\n`,
  'handlers': n => `import std.ui.{Button}\ncomponent A {\n  state n = 0\n${'Column { Button("a", on click => n += 1) '.repeat(n)}${' }'.repeat(n)}\n}\n`,
  patterns: n => `func f(a: int${'?'.repeat(n)}) {\n  match a { case ${'.some('.repeat(n)}b${')'.repeat(n)} => {}, case _ => {} }\n}\n`,
  'unknown names': n => `const a = ${'b('.repeat(n)}c${')'.repeat(n)}\n`,
  'what is never closed': n => `const a = ${'(['.repeat(n)}\n`,
  'code for other languages': n => `component A {\n${'<div style={{ a: '.repeat(n)}\n}\n`,
};

/** Pairs of a name and a text: each way with as many levels as there can be before the parser refuses. */
export const deepest = compiler => Object.entries(ways).map(([name, way]) => {
  const refuses = n => compiler.ask({ do: 'format', files: [{ path: 'main.mos', text: way(n) }] }).diagnostics.some(problem => problem.code === 'syntax.too_deep');
  let fine = 1, not = 300;
  if (!refuses(not)) return [name, way(not), not];
  while (not - fine > 1) {
    const middle = fine + not >> 1;
    if (refuses(middle)) not = middle;
    else fine = middle;
  }
  return [name, way(fine), fine];
});
