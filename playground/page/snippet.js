// Texts with places to fill in, as the protocol of language servers writes them: `$1`, `${2:a text}` and `${3|one,two|}`, and `$0` where the caret comes last.

/** @typedef {{ from: number, to: number }} Place */

/**
 * @param {string} snippet
 * @param {string} [margin] What each further line begins with.
 * @returns {{ text: string, places: Place[] }} The places in the order in which they are filled in. There is always one: without any, it is the end.
 */
export const readSnippet = (snippet, margin = '') => {
  /** @type {(Place & { number: number })[]} */
  const places = [];
  let text = '', at = 0;
  /** @param {string} end The letter that ends this part. */
  const read = end => {
    while (at < snippet.length && snippet[at] !== end) {
      const letter = snippet[at], rest = snippet.slice(at), [all, number, sign] = /^\$(?:(\d+)|\{(\d+)([}:|]))/.exec(rest)?.map((part, i, parts) => i === 1 ? part ?? parts[2] : i === 2 ? parts[3] : part) ?? [];
      if (letter === '\\' && at + 1 < snippet.length) text += snippet[at + 1], at += 2;
      else if (!all) text += letter === '\n' ? `\n${margin}` : letter, at++;
      else {
        const from = text.length;
        at += all.length;
        if (sign === ':') read('}'), at++;
        else if (sign === '|') {
          // The first of the choices is as good as any.
          const [choices] = /^(?:\\.|[^|\\])*/.exec(snippet.slice(at)) ?? [''];
          text += (/^(?:\\.|[^,\\])*/.exec(choices)?.[0] ?? '').replace(/\\(.)/g, '$1');
          at += choices.length + 2;
        }
        places.push({ number: Number(number), from, to: text.length });
      }
    }
  };
  read('');
  const last = places.filter(({ number }) => !number).slice(0, 1), others = places.filter(({ number }) => number).sort((a, b) => a.number - b.number);
  // The same number twice would mean the same text twice. Nobody sends that, and the first one is what is filled in.
  const once = others.filter(({ number }, i) => !i || others[i - 1].number !== number);
  return { text, places: [...once, ...last.length ? last : [{ from: text.length, to: text.length }]].map(({ from, to }) => ({ from, to })) };
};
