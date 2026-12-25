// Writes the declarations in files with the parser of TypeScript, in the form of `src/js/dump.rs`. The first argument is the package `typescript`, and standard input
// has the files, one on each line. After each file there is a line with a zero character.
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const ts = createRequire(import.meta.url)(process.argv[2]), K = ts.SyntaxKind;
let source, unread;

const quoted = text => '"' + Array.from(text, c => c >= ' ' && c <= '~' && c !== '"' && c !== '\\' ? c : `\\${c.codePointAt().toString(16)};`).join('') + '"';
const has = (node, kind) => !!node.modifiers?.some(it => it.kind === kind);
const list = (all, between = ', ') => all.map(ty).join(between);
const args = all => all?.length ? `<${list(all)}>` : '';
const typed = node => node ? `: ${ty(node)}` : '';
const docs = node => [ts.getLeadingCommentRanges, ts.getTrailingCommentRanges]
  .some(ranges => ranges(source.text, node.getFullStart())?.some(it => source.text.startsWith('/**', it.pos) && it.end - it.pos > 4)) ? '/**/ ' : '';
const path = node => node ? node.kind === K.QualifiedName ? `${path(node.left)}.${node.right.text}` : node.kind === K.PropertyAccessExpression ? `${path(node.expression)}.${node.name.text}` : node.getText(source) : '';
const generics = all => all?.length ? `<${all.map(it => it.name.text + (it.constraint ? ` extends ${ty(it.constraint)}` : '') + (it.default ? ` = ${ty(it.default)}` : '')).join(', ')}>` : '';
const isThis = param => param.name.text === 'this';
const sig = node => `${generics(node.typeParameters)}(${node.parameters.filter(it => !isThis(it)).map(it =>
  `${it.dotDotDotToken ? '...' : ''}${ts.isIdentifier(it.name) ? it.name.text : ''}${it.questionToken || it.initializer ? '?' : ''}${typed(it.type)}`).join(', ')})${typed(node.type)}`;
const simple = [K.StringLiteral, K.NumericLiteral, K.BigIntLiteral, K.NoSubstitutionTemplateLiteral];
const literal = node => node.kind === K.StringLiteral || node.kind === K.NoSubstitutionTemplateLiteral ? quoted(node.text) : node.getText(source).replace(/\s/g, '');
const key = name => !name ? '' : name.kind === K.ComputedPropertyName
  ? simple.includes(name.expression.kind) ? quoted(name.expression.text) : `[${path(name.expression)}]`
  : quoted(name.kind === K.NumericLiteral ? name.getText(source) : name.text);
/** The type of `const a = 1`. */
const value = node => !node.initializer || node.type ? typed(node.type)
  : [...simple, K.PrefixUnaryExpression, K.TrueKeyword, K.FalseKeyword].includes(node.initializer.kind) ? `: ${literal(node.initializer)}`
  : [K.Identifier, K.PropertyAccessExpression].includes(node.initializer.kind) ? `: typeof ${path(node.initializer)}` : '';

const member = node => {
  const start = docs(node)
    + (has(node, K.PrivateKeyword) || has(node, K.ProtectedKeyword) || node.name?.kind === K.PrivateIdentifier ? 'private ' : '')
    + (has(node, K.StaticKeyword) ? 'static ' : '') + (has(node, K.ReadonlyKeyword) ? 'readonly ' : '');
  const name = key(node.name) + (node.questionToken ? '?' : '');
  switch (node.kind) {
    case K.PropertySignature: case K.PropertyDeclaration: return start + name + value(node);
    case K.MethodSignature: case K.MethodDeclaration: return start + name + sig(node);
    case K.GetAccessor: return `${start}get ${name}${typed(node.type)}`;
    case K.SetAccessor: return `${start}set ${name}${typed(node.parameters.at(-1)?.type)}`;
    case K.Constructor: case K.ConstructSignature: return `${start}new${sig(node)}`;
    case K.CallSignature: return `${start}call${sig(node)}`;
    case K.IndexSignature: return `${start}[${ty(node.parameters[0].type)}]: ${node.type ? ty(node.type) : 'any'}`;
    default: throw Error(K[node.kind]);
  }
};
const members = all => `{${all.filter(it => it.kind !== K.SemicolonClassElement && it.kind !== K.ClassStaticBlockDeclaration).map(member).join('; ')}}`;
const change = (token, word) => !token ? '' : token.kind === K.MinusToken ? `-${word}` : `+${word}`;

const ty = node => {
  switch (node.kind) {
    case K.TypeReference: return path(node.typeName) + args(node.typeArguments);
    case K.ExpressionWithTypeArguments: return path(node.expression) + args(node.typeArguments);
    case K.LiteralType: return literal(node.literal);
    case K.TemplateLiteralType: return `template(${list(node.templateSpans.map(it => it.type))})`;
    case K.ArrayType: return `[${ty(node.elementType)}]`;
    case K.TupleType: return `tuple(${node.elements.map(it => it.kind === K.NamedTupleMember
      ? `${it.dotDotDotToken ? '...' : ''}${it.name.text}${it.questionToken ? '?' : ''}: ${ty(it.type)}`
      : it.kind === K.RestType ? `...: ${ty(it.type)}` : it.kind === K.OptionalType ? `?: ${ty(it.type)}` : `: ${ty(it)}`).join(', ')})`;
    case K.UnionType: return node.types.length === 1 ? ty(node.types[0]) : `(${list(node.types, ' | ')})`;
    case K.IntersectionType: return node.types.length === 1 ? ty(node.types[0]) : `(${list(node.types, ' & ')})`;
    case K.TypeLiteral: return members(node.members);
    case K.MappedType: return `{${change(node.readonlyToken, 'readonly')}[${node.typeParameter.name.text} in ${ty(node.typeParameter.constraint)}${node.nameType ? ` as ${ty(node.nameType)}` : ''}]${change(node.questionToken, '?')}${typed(node.type)}}`;
    case K.FunctionType: return `func${sig(node)}`;
    case K.ConstructorType: return `new${sig(node)}`;
    case K.ParenthesizedType: return ty(node.type);
    case K.TypeOperator: return node.operator === K.UniqueKeyword ? 'unique(symbol)' : `${ts.tokenToString(node.operator)}(${ty(node.type)})`;
    case K.InferType: return `infer ${node.typeParameter.name.text}${node.typeParameter.constraint ? ` extends ${ty(node.typeParameter.constraint)}` : ''}`;
    case K.IndexedAccessType: return `${ty(node.objectType)}[${ty(node.indexType)}]`;
    case K.ConditionalType: return `(${ty(node.checkType)} extends ${ty(node.extendsType)} ? ${ty(node.trueType)} : ${ty(node.falseType)})`;
    case K.TypeQuery: return node.exprName.kind === K.ImportType ? ty(node.exprName) : `typeof ${path(node.exprName)}${args(node.typeArguments)}`;
    case K.ImportType: return `${node.isTypeOf ? 'typeof ' : ''}import(${node.argument.literal.text}).${path(node.qualifier)}${args(node.typeArguments)}`;
    case K.TypePredicate: return `${node.assertsModifier ? 'asserts ' : ''}${node.parameterName.kind === K.ThisType ? 'this' : node.parameterName.text}${node.type ? ` is ${ty(node.type)}` : ''}`;
    default: return node.getText(source);
  }
};

const object = node => {
  const of = (kind, word) => (node.heritageClauses ?? []).filter(it => it.token === kind).map(it => ` ${word} ${list([...it.types])}`).join('');
  return `${generics(node.typeParameters)}${of(K.ExtendsKeyword, 'extends')}${of(K.ImplementsKeyword, 'implements')}${has(node, K.AbstractKeyword) ? ' abstract' : ''} ${members(node.members)}`;
};

const body = (all, indent) => {
  const links = [], out = [], line = text => ' '.repeat(indent) + text;
  for (const node of all) {
    const start = docs(node) + (has(node, K.DefaultKeyword) ? 'export default ' : has(node, K.ExportKeyword) ? 'export ' : ''), name = node.name?.text ?? '';
    const say = text => out.push(line(start + text));
    switch (node.kind) {
      case K.ImportDeclaration: {
        const file = node.moduleSpecifier.text, of = node.importClause, bindings = of?.namedBindings;
        if (!of) { links.push(line(`import ${file}`)); break; }
        if (of.name) links.push(line(`import ${of.name.text} = default of ${file}`));
        if (bindings?.kind === K.NamespaceImport) links.push(line(`import ${bindings.name.text} = * of ${file}`));
        else for (const it of bindings?.elements ?? []) links.push(line(`import ${it.name.text} = ${(it.propertyName ?? it.name).text} of ${file}`));
        break;
      }
      case K.ImportEqualsDeclaration:
        if (node.moduleReference.kind !== K.ExternalModuleReference) { say(`import ${name} = ${path(node.moduleReference)}`); break; }
        links.push(line(`import ${name} = = of ${node.moduleReference.expression.text}`));
        if (has(node, K.ExportKeyword)) links.push(line(`export ${name} = ${name}`));
        break;
      case K.ExportDeclaration: {
        const file = node.moduleSpecifier ? ` of ${node.moduleSpecifier.text}` : '', of = node.exportClause, type = node.isTypeOnly ? 'type ' : '';
        if (!of) links.push(line(`export ${type}*${file}`));
        else if (of.kind === K.NamespaceExport) links.push(line(`export ${type}${of.name.text} = *${file}`));
        else for (const it of of.elements) links.push(line(`export ${type || (it.isTypeOnly ? 'type ' : '')}${it.name.text} = ${(it.propertyName ?? it.name).text}${file}`));
        break;
      }
      // `export = class A { … }`
      case K.ExportAssignment:
        if (node.expression.kind === K.ClassExpression) { links.push(line(`export = ${node.expression.name.text}`)); say(`export class ${node.expression.name.text}${object(node.expression)}`); break; }
        links.push(line(`export ${node.isExportEquals ? '=' : 'default'} ${path(node.expression)}`)); break;
      case K.FunctionDeclaration: say(`function ${name}${sig(node)}`); break;
      case K.VariableStatement: for (const it of node.declarationList.declarations) {
        if (it.name.kind === K.ObjectBindingPattern) for (const { name } of it.name.elements) say(`value ${name.text}`);
        else say(`value ${it.name.text}${value(it)}`);
      } break;
      case K.TypeAliasDeclaration: say(`type ${name}${generics(node.typeParameters)} = ${ty(node.type)}`); break;
      case K.InterfaceDeclaration: say(`interface ${name}${object(node)}`); break;
      case K.ClassDeclaration: say(`class ${name}${object(node)}`); break;
      case K.EnumDeclaration: say(`${has(node, K.ConstKeyword) ? 'const ' : ''}enum ${name} {${node.members.map(it => key(it.name) + (!it.initializer ? '' : ` = ${
        [...simple, K.PrefixUnaryExpression].includes(it.initializer.kind) && !/[+~]/.test(it.initializer.getText(source)[0]) ? literal(it.initializer) : '?'}`)).join(', ')}}`); break;
      case K.ModuleDeclaration: {
        const what = node.flags & ts.NodeFlags.GlobalAugmentation ? 'global' : node.name.kind === K.StringLiteral ? `module ${name}` : `namespace ${name}`;
        say(what);
        let inner = node.body, depth = indent + 1;
        for (; inner?.kind === K.ModuleDeclaration; inner = inner.body) out.push(' '.repeat(depth++) + `export namespace ${inner.name.text}`);
        out.push(...body(inner?.statements ?? [], depth));
        break;
      }
      case K.NamespaceExportDeclaration: case K.EmptyStatement: case K.ExpressionStatement: case K.Block: break;
      default: unread.push(source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1);
    }
  }
  return [...links, ...out];
};

for (const file of readFileSync(0, 'utf8').split('\n').filter(Boolean)) {
  source = ts.createSourceFile(file, readFileSync(file, 'utf8'), ts.ScriptTarget.Latest, false);
  unread = [];
  let out;
  try { out = body(source.statements, 0) } catch (error) { out = [`failed ${error}`] }
  if (source.parseDiagnostics.length) out.unshift('broken');
  process.stdout.write([...out, ...unread.map(line => `unread ${line}`), '\0', ''].join('\n'));
}
