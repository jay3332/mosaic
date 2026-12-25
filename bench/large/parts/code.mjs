// A tag for templates of code. What is put in keeps the indentation of its place, `gone` takes its
// line away, several empty lines become one, and `#{` becomes `${`, which begins a value in Mosaic
// and in JavaScript alike.

export const gone = '\u0000'

export function code({ raw }, ...values) {
  let text = raw[0]
  values.forEach((value, i) => {
    const line = /[^\n]*$/.exec(text)[0]
    const indent = /^ */.exec(line)[0]
    const lines = Array.isArray(value) ? value.join('\n') || gone : String(value)
    text += lines.replaceAll('\n', `\n${indent}`) + raw[i + 1]
  })
  const lines = text.split('\n').filter((line) => line.trim() !== gone)
  while (lines[0]?.trim() === '') lines.shift()
  while (lines.at(-1)?.trim() === '') lines.pop()
  const depths = lines.filter((line) => line.trim() !== '').map((line) => /^ */.exec(line)[0].length)
  const depth = Math.min(...depths)
  return lines.map((line) => line.slice(depth).trimEnd()).join('\n').replace(/\n{3,}/g, '\n\n').replaceAll('#{', '${')
}
