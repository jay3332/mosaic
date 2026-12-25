// What the declarations say, for Node.
export const version = '1.4.2', origin = { x: 0, y: 0 }, count = 3;
export class Shape {
  constructor(name) { this.name = name }
  moveTo() { return this }
  getArea() { return 1 }
  addAll() {}
  async load(url) { return url }
  static make() { return new Shape('') }
}
export const area = points => points.length;
export const draw = () => {};
export const show = () => {};
export const find = () => undefined;
export const parse = () => origin;
export const largest = (...values) => Math.max(...values);
export const load = async url => new Shape(url);
export const wait = async () => {};
export const when = date => date;
export const each = (points, callback) => points.forEach(callback);
export const groups = () => new Uint8Array();
export const same = () => true;
export const large = value => value;
const hidden = text => text.length;
export { hidden as match };
export const anything = () => {}, several = () => 1, maker = () => () => {}, computed = () => {}, walk = () => {}, other = () => {};
export default name => new Shape(name);
