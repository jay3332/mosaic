// The middle and the spread of many times, and a table of them.

export function shuffled(list) {
  const rest = [...list]
  for (let i = rest.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1))
    ;[rest[i], rest[j]] = [rest[j], rest[i]]
  }
  return rest
}

const text = (x) => (Number.isInteger(x) ? String(x) : x >= 10_000 ? Math.round(x / 100) * 100 : x >= 100 ? Math.round(x) : x >= 10 ? x.toFixed(1) : x.toFixed(2))

export function middle(values) {
  const sorted = [...values].sort((a, b) => a - b)
  const half = sorted.length >> 1
  return sorted.length % 2 ? sorted[half] : (sorted[half - 1] + sorted[half]) / 2
}

function cell(values) {
  if (!values) return '–'
  const numbers = values.filter((x) => typeof x === 'number')
  if (!numbers.length) return values[0]
  const low = Math.min(...numbers)
  const high = Math.max(...numbers)
  return low === high ? text(low) : `${text(middle(numbers))} (${text(low)}–${text(high)})`
}

/** Prints one part as a table in Markdown. Times are in ms and memory in MB. */
export function compare(part, { samples, rounds, failed }, tools) {
  const measured = tools.filter(({ name }) => name in rounds)
  if (measured.length) {
    console.log(`\n| ${part} | ${measured.map(({ title }) => title).join(' | ')} |`)
    console.log(`|---|${measured.map(() => '---').join('|')}|`)
    for (const [what, values] of Object.entries(samples)) {
      console.log(`| ${what} | ${measured.map(({ name }) => cell(values[name])).join(' | ')} |`)
    }
    console.log(`| rounds | ${measured.map(({ name }) => rounds[name]).join(' | ')} |`)
  }
  for (const [name, why] of Object.entries(failed)) {
    console.log(`\n${tools.find((tool) => tool.name === name).title} could not be measured: ${why.split('\n')[0]}`)
  }
}
