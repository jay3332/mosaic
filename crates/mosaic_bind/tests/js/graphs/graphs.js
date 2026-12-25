const graphs = new Map;
export class Graph {
  static version = '4.5.1';
  static defaults = { responsive: true };
  static getGraph(key) { return graphs.get(key); }
  static register(...items) { for (const item of items) item.afterRegister?.(); }
  #data;
  constructor(item, config) { this.id = String(graphs.size); this.width = 300; this.options = config.options ?? {}; this.#data = config.data; graphs.set(item, this); }
  get data() { return this.#data; }
  set data(value) { this.#data = value; }
  update() {}
  resize() { return this; }
  toBase64Image() { return 'data:,'; }
  isPluginEnabled() { return false; }
  destroy() {}
}
export default Graph;
export const LineController = { id: 'line' }, BarController = { id: 'bar', afterRegister() {} };
export function scaleLinear(range = [0, 1]) {
  let domain = [0, 1];
  const scale = value => range[0] + (value - domain[0]) / (domain[1] - domain[0]) * (range[1] - range[0]);
  scale.domain = it => it === undefined ? domain : (domain = [...it], scale);
  scale.range = it => it === undefined ? range : (range = [...it], scale);
  scale.invert = value => value;
  scale.ticks = (count = 10) => Array.from({ length: count + 1 }, (_, at) => at / count);
  scale.copy = () => scaleLinear(range).domain(domain);
  return scale;
}
export const easings = { linear: t => t, easeInQuad: t => t * t, easeOutQuad: t => 1 - (1 - t) ** 2 };
export const max = (values, accessor = it => it) => { let most; for (const it of values) { const value = accessor(it); if (value != null && !(most >= value)) most = value; } return most; };
export const select = () => {
  const names = {};
  let text = '';
  const it = { attr: (name, value) => value === undefined ? names[name] ?? '' : (names[name] = String(value), it), text: value => value === undefined ? text : (text = value, it), on: () => it, size: () => 1 };
  return it;
};
