const main_added = (items, name) => {
  let out = share(items);
  for (let i = 0, end = out.length; i < end; i++) {
    if (out[i].$name === name) {
      out = ownList(out, 1);
      const r = out[i];
      out[i] = { $name: r.$name, $count: add(r.$count, 1) };
      return out;
    }
  }
  out = ownList(out, 1);
  out.push({ $name: name, $count: 1 });
  return out;
};

const main_total = items => int(share(items), 0, lambda);

const main_words = text => {
  let out = new Map();
  for (const word of split(text, ' ')) {
    const t = out.get(word);
    out = ownMap(out, 1);
    out.set(word, add(t !== undefined ? t : 0, 1));
  }
  return out;
};

const main_grid = (width, height) => {
  let grid = filled(height, filled(width, 0));
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      grid = ownList(grid, 1);
      const u = grid[y] = ownList(grid[y], grid);
      u[x] = mul(x, y);
    }
  }
  return grid;
};

const lambda = (n, x) => add(n, x.$count);

const int = (self, start, combine) => {
  let out = start;
  for (const x of share(self)) out = combine(out, x);
  return out;
};

export { main_added, main_total, main_words, main_grid, lambda as main_total.lambda };
