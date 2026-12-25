export default function chunk(values, size = 1) {
  const all = [];
  for (let at = 0; at < values.length; at += size) all.push(Array.from(values).slice(at, at + size));
  return all;
}
export { chunk };
