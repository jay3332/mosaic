/// A row. The labels are those of bench/web/shared/data.js.
class RowData {
  const RowData(this.id, this.label);

  final int id;
  final String label;
}

const _adjectives = ['pretty', 'large', 'big', 'small', 'tall', 'short', 'long', 'handsome', 'plain', 'quaint', 'clean', 'elegant', 'easy', 'angry', 'crazy', 'helpful', 'mushy', 'odd', 'unsightly', 'adorable', 'important', 'inexpensive', 'cheap', 'expensive', 'fancy'];
const _colours = ['red', 'yellow', 'blue', 'green', 'pink', 'brown', 'purple', 'brown', 'white', 'black', 'orange'];
const _nouns = ['table', 'chair', 'house', 'bbq', 'desk', 'car', 'pony', 'cookie', 'sandwich', 'burger', 'pizza', 'mouse', 'keyboard'];

List<RowData> buildRows(int count) {
  var seed = 1;
  String pick(List<String> words) {
    seed = seed * 2141 % 1000003;
    return words[seed % words.length];
  }

  return List.generate(count, (i) => RowData(i + 1, '${pick(_adjectives)} ${pick(_colours)} ${pick(_nouns)}'), growable: false);
}
