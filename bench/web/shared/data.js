// The rows every variant shows: the words of js-framework-benchmark with a seeded generator, so that all pages show
// the same text. Products stay below 2^31, so every language can compute this with ordinary integers.
const adjectives = ['pretty', 'large', 'big', 'small', 'tall', 'short', 'long', 'handsome', 'plain', 'quaint', 'clean', 'elegant', 'easy', 'angry', 'crazy', 'helpful', 'mushy', 'odd', 'unsightly', 'adorable', 'important', 'inexpensive', 'cheap', 'expensive', 'fancy'];
const colours = ['red', 'yellow', 'blue', 'green', 'pink', 'brown', 'purple', 'brown', 'white', 'black', 'orange'];
const nouns = ['table', 'chair', 'house', 'bbq', 'desk', 'car', 'pony', 'cookie', 'sandwich', 'burger', 'pizza', 'mouse', 'keyboard'];

let seed = 1, lastId = 0;

function pick(words) {
  seed = (seed * 2141) % 1000003;
  return words[seed % words.length];
}

/** A list of `count` new rows, each made by `make(id, label)`. */
export function build(count, make) {
  const rows = new Array(count);
  for (let i = 0; i < count; i++) rows[i] = make(++lastId, pick(adjectives) + ' ' + pick(colours) + ' ' + pick(nouns));
  return rows;
}
