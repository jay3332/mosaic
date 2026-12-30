// Names and sample texts of the generated program. Everything follows from one seed, so the same
// count gives the same files on every computer.

/** Numbers that look random and are always the same (mulberry32). */
export function chance(seed) {
  let state = seed >>> 0
  const next = () => {
    state = (state + 0x6d2b79f5) >>> 0
    let t = state
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
  const int = (low, high) => low + Math.floor(next() * (high - low + 1))
  const pick = (list) => list[int(0, list.length - 1)]
  const shuffled = (list) => {
    const rest = [...list]
    for (let i = rest.length - 1; i > 0; i--) {
      const j = int(0, i)
      ;[rest[i], rest[j]] = [rest[j], rest[i]]
    }
    return rest
  }
  return { int, pick, shuffled, is: (share) => next() < share }
}

// None of them is a type of either library.
const nouns = [
  'invoice', 'customer', 'payment', 'refund', 'shipment', 'contract', 'ticket', 'employee',
  'project', 'asset', 'vendor', 'budget', 'expense', 'lead', 'campaign', 'booking',
  'meeting', 'report', 'claim', 'quote', 'parcel', 'vehicle', 'driver', 'warehouse',
  'recipe', 'supplier', 'tender', 'permit', 'audit', 'incident', 'release', 'survey',
  'course', 'lesson', 'student', 'exam', 'grant', 'member', 'visitor', 'sensor',
  'alarm', 'outage', 'server', 'license', 'voucher', 'coupon', 'renewal', 'dispute',
  'donation', 'auction', 'harvest', 'festival', 'concert', 'museum', 'garden', 'orchard',
  'clinic', 'patient', 'nurse', 'kitchen', 'bridge', 'tunnel', 'ferry', 'tractor',
]
const kinds = ['', 'partner', 'internal', 'yearly', 'remote', 'shared', 'special', 'regional']
const places = [
  'billing', 'sales', 'stock', 'support', 'people', 'travel', 'legal', 'marketing',
  'research', 'transport', 'buildings', 'training', 'health', 'events', 'energy', 'safety',
]
const regions = ['', 'north', 'south', 'east', 'west']

const upper = (word) => word[0].toUpperCase() + word.slice(1)
const plural = (word) => (/(s|x|ch|sh)$/.test(word) ? `${word}es` : /[^aeiou]y$/.test(word) ? `${word.slice(0, -1)}ies` : `${word}s`)
const article = (words) => (/^[aeiou]/.test(words) ? `an ${words}` : `a ${words}`)

/** One name in every form that the files need. */
function named(words) {
  const many = [...words.slice(0, -1), plural(words.at(-1))]
  return {
    Type: words.map(upper).join(''),
    snake: words.join('_'),
    kebab: words.join('-'),
    word: words.at(-1),
    text: words.join(' '),
    a: article(words.join(' ')),
    Title: upper(words.join(' ')),
    many: { word: many.at(-1), snake: many.join('_'), kebab: many.join('-'), text: many.join(' '), Title: upper(many.join(' ')) },
  }
}

export const feature = (index) =>
  named([kinds[Math.floor(index / nouns.length)], nouns[index % nouns.length]].filter(Boolean))
export const area = (index) =>
  named([places[index % places.length], regions[Math.floor(index / places.length)]].filter(Boolean))
export const most_features = nouns.length * kinds.length
export const most_areas = places.length * regions.length

/** What can be true of a thing: four words with a signal each. The third one is the good end. */
export const statuses = [
  [['draft', 'plain'], ['sent', 'info'], ['paid', 'good'], ['overdue', 'bad']],
  [['planned', 'plain'], ['running', 'info'], ['finished', 'good'], ['failed', 'bad']],
  [['fresh', 'info'], ['paused', 'plain'], ['active', 'good'], ['blocked', 'bad']],
  [['asked', 'plain'], ['waiting', 'careful'], ['agreed', 'good'], ['refused', 'bad']],
  [['open', 'info'], ['stuck', 'careful'], ['solved', 'good'], ['lost', 'bad']],
  [['ordered', 'plain'], ['packed', 'info'], ['arrived', 'good'], ['missing', 'bad']],
]

/** More facts about a thing: name, type, and how one is made. */
export const facts = [
  ['place', 'string', (c) => c.pick(['Lisbon', 'Oslo', 'Graz', 'Lyon', 'Porto', 'Turku', 'Ghent', 'Leeds', 'Bern', 'Malmö'])],
  ['reference', 'string', (c) => `${c.pick(['A', 'B', 'K', 'R'])}-${c.int(1000, 9899)}`],
  ['contact', 'string', (c) => `${c.pick(['ana', 'ben', 'cleo', 'dora', 'emil', 'finn'])}@example.com`],
  ['season', 'string', (c) => c.pick(['Spring', 'Summer', 'Autumn', 'Winter'])],
  ['phase', 'string', (c) => c.pick(['First', 'Second', 'Third', 'Last'])],
  ['parts', 'int', (c) => c.int(1, 40)],
  ['hours', 'int', (c) => c.int(2, 90)],
  ['boxes', 'int', (c) => c.int(1, 30)],
  ['visits', 'int', (c) => c.int(3, 250)],
]

const things = [
  'Paper', 'Chairs', 'Lamps', 'Bread', 'Maps', 'Tiles', 'Seeds', 'Ropes', 'Books', 'Bikes', 'Pumps', 'Tents',
  'Glasses', 'Doors', 'Boots', 'Radios', 'Masks', 'Pianos', 'Ladders', 'Clocks', 'Kettles', 'Carpets', 'Shelves', 'Stamps',
]
const goals = [
  'the print shop', 'the workshop', 'the old mill', 'the harbor', 'the school', 'the night shift', 'the summer camp',
  'the reading room', 'the new office', 'the market', 'the theater', 'the long hall', 'the river house', 'the station',
]
const owners = [
  'Ana Duarte', 'Ben Osei', 'Cleo Marsh', 'Dora Lind', 'Emil Novak', 'Finn Aalto', 'Greta Holm', 'Hugo Silva',
  'Ines Prado', 'Jonas Weber', 'Kaya Demir', 'Liam Byrne', 'Mira Costa', 'Nils Berg', 'Olga Petrova', 'Pablo Ruiz',
]
export const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
export const happened = [
  'Somebody asked for it', 'The first half arrived', 'The price was agreed', 'Two pages were added',
  'A copy went to the archive', 'The plan was changed', 'It was checked again', 'The owner changed',
  'A question was answered', 'The date was moved', 'The papers were signed', 'It was sent out',
]
export const hints = [
  'Urgent ones have a red dot.', 'Choose one to see all about it.', 'Search looks at the start of the title.',
  'What is removed is gone for good.', 'Numbers are from this morning.', 'A colleague may change it, too.',
]

export const day = (c) => `${c.pick(months)} ${c.int(1, 28)}`

/** One thing of the list on a page. */
export function sample(c, more) {
  const owner = c.pick(owners)
  return {
    title: `${c.pick(things)} for ${c.pick(goals)}`,
    owner,
    mark: owner.split(' ').map((part) => part[0]).join(''),
    status: c.int(0, 3),
    amount: c.int(12, 980),
    due: day(c),
    done: c.int(1, 19) * 5,
    urgent: c.is(0.3),
    more: more.map(([, , make]) => make(c)),
  }
}
