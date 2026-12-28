Object.defineProperty(exports, '__esModule', { value: true });
const others = {};
function textToLens(text) { return text.length; }
exports.compile = textToLens;
exports.focus = by => by * 2;
// Nobody can read which names these are.
for (const key of Object.keys(others)) exports[key] = others[key];
